#!/usr/bin/env bash
set -euo pipefail
skip_extras=0
case "${1:-}" in
    --skip-extras) skip_extras=1; shift ;;
    --help|-h) echo "Uso: scripts/install-linux.sh [--skip-extras]"; exit 0 ;;
esac
if (( $# )); then echo "Opção desconhecida: $1" >&2; exit 2; fi
if [[ "$(uname -s)" != Linux || "$EUID" == 0 ]]; then
    echo "Execute no Linux como usuário do gabinete, sem sudo." >&2
    exit 1
fi
cd "$(dirname "$0")/.."
command -v cargo >/dev/null || { echo "Instale Rust via rustup antes de continuar." >&2; exit 1; }
cargo build --release --locked
install -D -m 755 target/release/karaoke "$HOME/.local/bin/karaoke"
install -D -m 755 scripts/kiosk-session.sh "$HOME/.local/bin/palco-session"
install -D -m 755 scripts/check-linux.sh "$HOME/.local/bin/palco-check"
install -D -m 755 scripts/audio-pch.sh "$HOME/.local/bin/palco-audio-pch"
if (( ! skip_extras )); then
    if ! "$HOME/.local/bin/palco-check"; then
        echo "Palco instalado. Há recursos opcionais pendentes; execute ~/.local/bin/palco-check para tentar novamente." >&2
    fi
fi
echo "Instalado em $HOME/.local/bin/karaoke"
