#!/usr/bin/env bash
set -euo pipefail
: "${XDG_RUNTIME_DIR:?Inicie por uma sessão PAM/logind}"
config="${XDG_CONFIG_HOME:-$HOME/.config}/palco/kiosk.conf"
if [[ -r "$config" ]]; then
    # Configuração local administrada pelo proprietário da conta do gabinete.
    source "$config"
fi
if [[ -n "${PALCO_DISPLAY_MODE:-}" ]] && command -v xrandr >/dev/null; then
    palco_display=$(xrandr --query | awk '$2 == "connected" {print $1; exit}')
    if [[ -n "$palco_display" ]]; then
        xrandr --output "$palco_display" --mode "$PALCO_DISPLAY_MODE" || true
    fi
fi
export PATH="$HOME/.local/bin:$PATH"
# O gabinete PCH usa dois conversores independentes: rosa e azul.
if [[ "${PALCO_AUDIO_PROFILE:-}" == pch-dual ]]; then
    "$HOME/.local/bin/palco-audio-pch"
fi
runtime="${XDG_DATA_HOME:-$HOME/.local/share}/palco/runtime"
mkdir -p "$runtime"
if [[ -z "${WAYLAND_DISPLAY:-}${DISPLAY:-}" ]]; then export PALCO_REQUIRE_CAGE=1; fi
if ! timeout 600 "$HOME/.local/bin/palco-check" >> "$runtime/check.log" 2>&1; then
    echo "Checkup incompleto. Consulte $runtime/check.log" >&2
fi
if [[ -x "$runtime/spleeter/bin/spleeter" && -f "$runtime/models/2stems/.probe" ]]; then
    export MODEL_PATH="$runtime/models"
    export PATH="$runtime/spleeter/bin:$PATH"
fi
args=()
if [[ -n "${PALCO_ENCODER:-}" ]]; then
    args+=(--input "$PALCO_ENCODER")
fi
if [[ -n "${WAYLAND_DISPLAY:-}${DISPLAY:-}" ]]; then
    exec "$HOME/.local/bin/karaoke" "${args[@]}"
fi
exec cage -- "$HOME/.local/bin/karaoke" "${args[@]}"
