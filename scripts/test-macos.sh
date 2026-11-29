#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$(brew --prefix)/bin:$PATH"
export PKG_CONFIG_PATH="$(brew --prefix mpv)/lib/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
export XDG_DATA_HOME="${PALCO_MAC_DATA:-$PWD/.palco-mac}"
if [[ -x "$XDG_DATA_HOME/spleeter-env/bin/spleeter" && -f "$XDG_DATA_HOME/spleeter-models/2stems/.probe" ]]; then
    export PALCO_SPLEETER="$XDG_DATA_HOME/spleeter-env/bin/spleeter"
    export MODEL_PATH="$XDG_DATA_HOME/spleeter-models"
fi
mkdir -p "$XDG_DATA_HOME"
if [[ ! -e "$XDG_DATA_HOME/palco/musicas/Palco - Teste.mp4" ]]; then
    scripts/demo.sh
fi
cargo build --locked
exec target/debug/karaoke --windowed
