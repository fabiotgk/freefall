//! Ailiv fork: `open "Name"` on Linux. Opens an app by its .desktop entry
//! (`gio launch`), or a link, file or folder with `xdg-open`. No pointer or
//! keyboard input, so it never goes through the Super key or the overview.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Names that mean "the web browser", whatever the user's default is.
const BROWSER_WORDS: [&str; 6] = ["browser", "web browser", "navegador", "internet", "navegador web", "safari"];

/// Open `name`. Ok: the name to report as the opened app.
pub fn open(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("bad_command: open needs a name".into());
    }
    if is_link_or_path(name) {
        spawn(Command::new("xdg-open").arg(expand_home(name)))?;
        return Ok(name.to_string());
    }
    let wanted = name.to_lowercase();
    let entries = desktop_entries();
    let entry = if BROWSER_WORDS.contains(&wanted.as_str()) {
        default_browser().and_then(|id| entries.iter().find(|e| e.id == id).cloned())
    } else {
        None
    }
    .or_else(|| best_match(&entries, &wanted))
    .ok_or_else(|| format!("bad_command: no app named {name:?} on this computer"))?;
    spawn(Command::new("gio").arg("launch").arg(&entry.path))?;
    Ok(entry.name)
}

fn is_link_or_path(s: &str) -> bool {
    s.contains("://") || s.starts_with("mailto:") || s.starts_with('/') || s.starts_with("~/")
}

fn expand_home(s: &str) -> String {
    match (s.strip_prefix("~/"), std::env::var("HOME")) {
        (Some(rest), Ok(home)) => format!("{home}/{rest}"),
        _ => s.to_string(),
    }
}

/// Start `cmd` detached; a thread reaps it.
fn spawn(cmd: &mut Command) -> Result<(), String> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("bad_command: could not start the launcher: {e}"))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// File name, e.g. `google-chrome.desktop`.
    pub id: String,
    pub name: String,
    pub path: PathBuf,
}

fn application_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(home) = std::env::var("HOME") {
        dirs.push(PathBuf::from(&home).join(".local/share/applications"));
        dirs.push(PathBuf::from(&home).join(".local/share/flatpak/exports/share/applications"));
    }
    for d in [
        "/usr/local/share/applications",
        "/usr/share/applications",
        "/var/lib/snapd/desktop/applications",
        "/var/lib/flatpak/exports/share/applications",
    ] {
        dirs.push(PathBuf::from(d));
    }
    dirs
}

fn desktop_entries() -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for dir in application_dirs() {
        let Ok(read) = std::fs::read_dir(&dir) else { continue };
        for f in read.flatten() {
            let path = f.path();
            let Some(id) = path.file_name().and_then(|n| n.to_str()).map(str::to_string) else { continue };
            // The first directory wins, as in the XDG lookup order.
            if !id.ends_with(".desktop") || out.iter().any(|e| e.id == id) {
                continue;
            }
            if let Some(entry) = parse_entry(&path, &id) {
                out.push(entry);
            }
        }
    }
    out
}

/// `Name=` of the `[Desktop Entry]` group; None for hidden or non-app entries.
fn parse_entry(path: &Path, id: &str) -> Option<Entry> {
    let text = std::fs::read_to_string(path).ok()?;
    parse_entry_text(&text, id, path)
}

pub fn parse_entry_text(text: &str, id: &str, path: &Path) -> Option<Entry> {
    let mut in_main = false;
    let mut name = None;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_main = line == "[Desktop Entry]";
            continue;
        }
        if !in_main {
            continue;
        }
        if line == "Hidden=true" || line == "NoDisplay=true" || line.starts_with("Type=") && line != "Type=Application" {
            return None;
        }
        if let Some(v) = line.strip_prefix("Name=")
            && name.is_none()
        {
            name = Some(v.trim().to_string());
        }
    }
    Some(Entry {
        id: id.to_string(),
        name: name?,
        path: path.to_path_buf(),
    })
}

/// Exact name or id first, then a name that starts with or contains `wanted`.
pub fn best_match(entries: &[Entry], wanted: &str) -> Option<Entry> {
    let stem = |e: &Entry| e.id.trim_end_matches(".desktop").to_lowercase();
    let lname = |e: &Entry| e.name.to_lowercase();
    entries
        .iter()
        .find(|e| lname(e) == wanted || stem(e) == wanted)
        .or_else(|| entries.iter().find(|e| lname(e).starts_with(wanted)))
        .or_else(|| entries.iter().find(|e| lname(e).contains(wanted) || stem(e).contains(wanted)))
        .cloned()
}

fn default_browser() -> Option<String> {
    let out = Command::new("xdg-settings")
        .args(["get", "default-web-browser"])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let id = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (!id.is_empty()).then_some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(id: &str, name: &str) -> Entry {
        Entry {
            id: id.into(),
            name: name.into(),
            path: PathBuf::from(id),
        }
    }

    #[test]
    fn matches_exact_then_prefix_then_contains() {
        let all = [
            e("org.gnome.Nautilus.desktop", "Files"),
            e("google-chrome.desktop", "Google Chrome"),
            e("firefox_firefox.desktop", "Firefox Web Browser"),
        ];
        assert_eq!(best_match(&all, "google chrome").unwrap().id, "google-chrome.desktop");
        assert_eq!(best_match(&all, "google-chrome").unwrap().id, "google-chrome.desktop");
        assert_eq!(best_match(&all, "firefox").unwrap().id, "firefox_firefox.desktop");
        assert_eq!(best_match(&all, "chrome").unwrap().id, "google-chrome.desktop");
        assert!(best_match(&all, "photoshop").is_none());
    }

    #[test]
    fn reads_the_main_group_only_and_skips_hidden() {
        let p = Path::new("x.desktop");
        let text = "[Desktop Entry]\nType=Application\nName=Google Chrome\n[Desktop Action new]\nName=New Window\n";
        assert_eq!(parse_entry_text(text, "x.desktop", p).unwrap().name, "Google Chrome");
        assert!(parse_entry_text("[Desktop Entry]\nName=A\nNoDisplay=true\n", "a.desktop", p).is_none());
        assert!(parse_entry_text("[Desktop Entry]\nType=Link\nName=A\n", "a.desktop", p).is_none());
    }

    #[test]
    fn links_and_paths_go_to_xdg_open() {
        assert!(is_link_or_path("https://www.google.com/search?q=tempo"));
        assert!(is_link_or_path("~/Downloads"));
        assert!(!is_link_or_path("Google Chrome"));
    }
}
