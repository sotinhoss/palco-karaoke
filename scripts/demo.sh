#!/usr/bin/env bash
set -euo pipefail
dir="${XDG_DATA_HOME:-$HOME/.local/share}/palco/musicas"
mkdir -p "$dir"
ffmpeg -nostdin -v error -n -f lavfi -i 'testsrc2=size=1280x720:rate=30' \
    -f lavfi -i 'sine=frequency=440:sample_rate=44100' -t 12 -c:v libx264 -pix_fmt yuv420p -c:a aac "$dir/Palco - Teste.mp4"
ffmpeg -nostdin -v error -n -f lavfi -i 'sine=frequency=220:sample_rate=44100' -t 12 "$dir/Palco - Teste.instrumental.wav"
cat > "$dir/Palco - Teste.lrc" <<'LRC'
[00:01.00]Luz no palco
[00:04.00]O som começa
[00:07.00]Cante comigo
[00:10.00]Até o fim
LRC
cat > "$dir/Palco - Teste.lyricsfile.yaml" <<'YAML'
version: "1.0"
lines:
  - text: "Luz no palco"
    start_ms: 1000
    end_ms: 4000
    words:
      - {text: "Luz ", start_ms: 1000, end_ms: 1800}
      - {text: "no ", start_ms: 1800, end_ms: 2400}
      - {text: "palco", start_ms: 2400, end_ms: 4000}
  - {text: "O som começa", start_ms: 4000, end_ms: 7000}
  - {text: "Cante comigo", start_ms: 7000, end_ms: 10000}
  - {text: "Até o fim", start_ms: 10000, end_ms: 12000}
YAML
