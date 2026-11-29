#!/usr/bin/env bash
set -euo pipefail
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
"$HOME/.local/bin/palco-check"
echo "Instalado em $HOME/.local/bin/karaoke"
