#!/usr/bin/env bash
set -euo pipefail
# Não permitir que reconectar um cabo selecione a mesma fonte nos dois ADCs.
if command -v pactl >/dev/null && pactl list short modules | grep -q module-switch-on-port-available; then
    pactl unload-module module-switch-on-port-available
fi
amixer -q -c PCH cset name='Input Source',index=0 'Rear Mic'
amixer -q -c PCH cset name='Input Source',index=1 Line
amixer -q -c PCH cset name='Capture Switch',index=0 on,on
amixer -q -c PCH cset name='Capture Switch',index=1 on,on
