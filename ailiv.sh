#!/usr/bin/env bash
# Atalho Ailiv para o Freefall no Linux (X11).
#
#   ./ailiv.sh "abra o navegador e pesquise o clima em São Paulo"          # controla o PC, sem perguntar
#   ./ailiv.sh --simular "abra o navegador ..."                             # só mostra o plano, não clica
#   ./ailiv.sh --parar                                                      # desliga o cérebro
#
# Modelo: seu plano do ChatGPT via Codex CLI (`codex login`), sem chave de API.
# As capturas de tela vão para a OpenAI enquanto uma tarefa roda.
# Autônomo: não pede SIM nem confirmação. Esc duas vezes para tudo; mexer no mouse/teclado pausa.
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"

PORTA=8765
BRAIN_URL="ws://127.0.0.1:$PORTA/v1/session"
CLIENTE=clients/target/release/freefall-linux
LOG=.scratch/brain.log
MODO=drive
SEGUNDOS=180

escutando() { (exec 3<>"/dev/tcp/127.0.0.1/$PORTA") 2>/dev/null; }

case "${1:-}" in
  --parar)
    pkill -f "freefall serve --host 127.0.0.1 --port $PORTA" && echo "cérebro desligado" || echo "cérebro não estava rodando"
    exit 0 ;;
  --simular) MODO=dry-run; shift ;;
esac

PEDIDO="${1:-}"
if [ -z "$PEDIDO" ]; then
  sed -n '4,6p' "$0" | sed 's/^# *//'
  exit 2
fi

if [ ! -x "$CLIENTE" ]; then
  echo "compilando o cliente Linux (uma vez)..."
  PATH="$HOME/.cargo/bin:$PATH" cargo build --locked --release --manifest-path clients/Cargo.toml -p freefall-linux
fi

if ! escutando; then
  mkdir -p .scratch/runs
  nohup .venv/bin/freefall serve --host 127.0.0.1 --port "$PORTA" \
    --config ailiv/cerebro.toml --provider chatgpt: --decider local --stt-language pt-BR \
    --runs-dir .scratch/runs >"$LOG" 2>&1 &
  for _ in $(seq 50); do escutando && break; sleep 0.2; done
  escutando || { echo "o cérebro não subiu; veja $LOG"; exit 1; }
fi

exec "$CLIENTE" --autonomo --brain "$BRAIN_URL" --mode "$MODO" --seconds "$SEGUNDOS" --text "$PEDIDO"
