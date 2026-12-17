//! Ailiv fork: microphone and speaker for Live mode, through PipeWire's own
//! tools (`pw-record`, `pw-play`), with ALSA's (`arecord`, `aplay`) as the
//! fallback. Audio is PCM16 24 kHz mono, the protocol's format.

use std::io::{Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};

const RATE: &str = "24000";

/// The microphone: a recorder process and a thread that reads its output.
pub struct Mic {
    child: Option<Child>,
    rx: Receiver<Vec<u8>>,
    /// An odd byte from the last read, the first half of a sample.
    carry: Option<u8>,
}

impl Mic {
    pub fn start() -> Result<Mic, String> {
        if let Some(path) = std::env::var_os("FREEFALL_MIC_FILE") {
            return Mic::from_file(path.into());
        }
        let mut child = spawn_first(&[
            ("pw-record", &["--rate", RATE, "--channels", "1", "--format", "s16", "-"][..]),
            ("arecord", &["-q", "-f", "S16_LE", "-r", RATE, "-c", "1", "-t", "raw", "-"][..]),
        ], true)
        .map_err(|e| format!("no microphone recorder (pw-record or arecord): {e}"))?;
        let mut out = child.stdout.take().ok_or("recorder has no output")?;
        let (tx, rx) = channel();
        std::thread::Builder::new()
            .name("freefall-mic".into())
            .spawn(move || {
                // 50 ms chunks: 24000 samples/s * 2 bytes / 20.
                let mut buf = vec![0u8; 2400];
                loop {
                    match out.read(&mut buf) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => {
                            if tx.send(buf[..n].to_vec()).is_err() {
                                return;
                            }
                        }
                    }
                }
            })
            .map_err(|e| format!("mic thread: {e}"))?;
        Ok(Mic { child: Some(child), rx, carry: None })
    }

    /// Tests only (`FREEFALL_MIC_FILE`): play a raw PCM16 24 kHz mono file
    /// in real time after 3 s of silence, then silence, instead of the mic.
    fn from_file(path: std::path::PathBuf) -> Result<Mic, String> {
        let speech = std::fs::read(&path).map_err(|e| format!("FREEFALL_MIC_FILE: {e}"))?;
        let (tx, rx) = channel();
        std::thread::Builder::new()
            .name("freefall-mic-file".into())
            .spawn(move || {
                let chunk = 2400; // 50 ms
                let silence = vec![0u8; chunk];
                let lead = std::iter::repeat_n(silence.as_slice(), 60); // 3 s
                let mut audio = lead.chain(speech.chunks(chunk)).chain(std::iter::repeat(silence.as_slice()));
                let t0 = std::time::Instant::now();
                for i in 0u64.. {
                    let Some(c) = audio.next() else { return };
                    if tx.send(c.to_vec()).is_err() {
                        return;
                    }
                    let due = t0 + std::time::Duration::from_millis(50 * (i + 1));
                    std::thread::sleep(due.saturating_duration_since(std::time::Instant::now()));
                }
            })
            .map_err(|e| format!("mic thread: {e}"))?;
        eprintln!("teste: microfone substituído por {}", path.display());
        Ok(Mic { child: None, rx, carry: None })
    }

    /// Everything recorded since the last call.
    pub fn drain(&mut self) -> Vec<u8> {
        let mut all: Vec<u8> = self.carry.take().into_iter().collect();
        while let Ok(chunk) = self.rx.try_recv() {
            all.extend_from_slice(&chunk);
        }
        // Keep whole samples; an odd byte waits for the next call.
        if all.len() % 2 == 1 {
            self.carry = all.pop();
        }
        all
    }
}

impl Drop for Mic {
    fn drop(&mut self) {
        if let Some(c) = self.child.as_mut() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// The speaker: a player process fed on stdin. Started on the first chunk.
#[derive(Default)]
pub struct Speaker {
    child: Option<(Child, ChildStdin)>,
    failed: bool,
}

impl Speaker {
    pub fn play(&mut self, pcm: &[u8]) {
        if self.failed {
            return;
        }
        if self.child.is_none() {
            match spawn_first(&[
                ("pw-play", &["--rate", RATE, "--channels", "1", "--format", "s16", "-"][..]),
                ("aplay", &["-q", "-f", "S16_LE", "-r", RATE, "-c", "1", "-t", "raw", "-"][..]),
            ], false)
            {
                Ok(mut c) => match c.stdin.take() {
                    Some(stdin) => self.child = Some((c, stdin)),
                    None => self.failed = true,
                },
                Err(e) => {
                    eprintln!("sem saída de som (pw-play ou aplay): {e}");
                    self.failed = true;
                    return;
                }
            }
        }
        if let Some((_, stdin)) = self.child.as_mut()
            && stdin.write_all(pcm).is_err()
        {
            self.failed = true;
        }
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        if let Some((mut c, stdin)) = self.child.take() {
            drop(stdin);
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// Start the first program of `candidates` that exists.
fn spawn_first(candidates: &[(&str, &[&str])], record: bool) -> Result<Child, String> {
    let mut last = String::from("not found");
    for (program, args) in candidates {
        let mut cmd = Command::new(program);
        cmd.args(*args).stderr(Stdio::null());
        if record {
            cmd.stdin(Stdio::null()).stdout(Stdio::piped());
        } else {
            cmd.stdin(Stdio::piped()).stdout(Stdio::null());
        }
        match cmd.spawn() {
            Ok(c) => return Ok(c),
            Err(e) => last = format!("{program}: {e}"),
        }
    }
    Err(last)
}
