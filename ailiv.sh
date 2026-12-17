#!/usr/bin/env bash
# Atalho Ailiv para o Freefall no Linux (X11).
#
#   ./ailiv.sh "abra o navegador e pesquise o clima em São Paulo"          # controla o PC, sem perguntar
#   ./ailiv.sh --voz                                                        # fale com ele (GPT Realtime); Esc 2x para sair
#   ./ailiv.sh --voz --falar                                                # idem, e ele responde em voz alta
#   ./ailiv.sh --voz-gemini [--falar]                                       # idem com o Gemini Live
#   ./ailiv.sh --simular "abra o navegador ..."                             # só mostra o plano, não clica
#   ./ailiv.sh --parar                                                      # desliga o cérebro
#
# Texto: gpt-6-luna pela chave de API (~/.config/ailiv/openai.key); FREEFALL_PROVEDOR=chatgpt: usa o plano.
# Voz: GPT Realtime (~/.config/ailiv/openai.key) ou Gemini Live (~/.config/ailiv/gemini.key), fora do Git.
# As capturas de tela (e, no modo voz, o microfone) vão para o modelo enquanto roda.
# Autônomo: não pede SIM nem confirmação. Esc duas vezes para tudo; mexer no mouse/teclado pausa.
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"

PORTA=8765
BRAIN_URL="ws://127.0.0.1:$PORTA/v1/session"
CLIENTE=clients/target/release/freefall-linux
LOG=.scratch/brain.log
CHAVE_GEMINI="$HOME/.config/ailiv/gemini.key"
CHAVE_OPENAI="$HOME/.config/ailiv/openai.key"
MODO=drive
SEGUNDOS=180
# Planejador: gpt-6-luna pela chave de API (~/.config/ailiv/openai.key): 0,5-0,9 s por
# passo, contra ~2,8 s do plano do ChatGPT via Codex (medido em 17/12/2026, qualquer modelo).
# Pelo plano do ChatGPT (login em ~/.config/ailiv/codex-freefall, conta do DevNX Control):
# FREEFALL_PROVEDOR=chatgpt: ./ailiv.sh ...
PROVEDOR="${FREEFALL_PROVEDOR:-openai:gpt-6-luna}"
CODEX_FREEFALL="$HOME/.config/ailiv/codex-freefall"
VOZ=()

escutando() { (exec 3<>"/dev/tcp/127.0.0.1/$PORTA") 2>/dev/null; }

case "${1:-}" in
  --parar)
    if pkill -f "freefall serve --host 127.0.0.1 --port $PORTA"; then
      for _ in $(seq 50); do escutando || break; sleep 0.2; done
      echo "cérebro desligado"
    else
      echo "cérebro não estava rodando"
    fi
    exit 0 ;;
  --simular) MODO=dry-run; shift ;;
  --voz|--voz-gemini)
    VOZ=(--voz); SEGUNDOS=3600
    [ "$1" = "--voz-gemini" ] && VOZ+=(--voz-modelo gemini-live:gemini-4-live)
    shift
    [ "${1:-}" = "--falar" ] && { VOZ+=(--falar); shift; } ;;
esac

PEDIDO="${1:-}"
if [ -z "$PEDIDO" ] && [ ${#VOZ[@]} -eq 0 ]; then
  sed -n '4,9p' "$0" | sed 's/^# *//'
  exit 2
fi

if [ ! -x "$CLIENTE" ]; then
  echo "compilando o cliente Linux (uma vez)..."
  PATH="$HOME/.cargo/bin:$PATH" cargo build --locked --release --manifest-path clients/Cargo.toml -p freefall-linux
fi

if ! escutando; then
  mkdir -p .scratch/runs
  # A chave do Gemini só entra no ambiente do cérebro, lida do arquivo local.
  if [ -r "$CHAVE_GEMINI" ]; then
    GEMINI_API_KEY="$(tr -d '[:space:]' <"$CHAVE_GEMINI")"
    export GEMINI_API_KEY
  fi
  if [ -r "$CHAVE_OPENAI" ]; then
    OPENAI_API_KEY="$(tr -d '[:space:]' <"$CHAVE_OPENAI")"
    export OPENAI_API_KEY
  fi
  [ -r "$CODEX_FREEFALL/auth.json" ] && export CODEX_HOME="$CODEX_FREEFALL"
  nohup .venv/bin/freefall serve --host 127.0.0.1 --port "$PORTA" \
    --config ailiv/cerebro.toml --provider "$PROVEDOR" --decider local --stt-language pt-BR \
    --runs-dir .scratch/runs >"$LOG" 2>&1 &
  unset GEMINI_API_KEY OPENAI_API_KEY
  for _ in $(seq 50); do escutando && break; sleep 0.2; done
  escutando || { echo "o cérebro não subiu; veja $LOG"; exit 1; }
fi

if [ ${#VOZ[@]} -gt 0 ]; then
  exec "$CLIENTE" --autonomo "${VOZ[@]}" --brain "$BRAIN_URL" --mode "$MODO" --seconds "$SEGUNDOS"
fi
exec "$CLIENTE" --autonomo --brain "$BRAIN_URL" --mode "$MODO" --seconds "$SEGUNDOS" --text "$PEDIDO"
