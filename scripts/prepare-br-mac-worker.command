#!/bin/zsh
set -o pipefail
export PATH="/opt/homebrew/bin:/usr/local/bin:$PATH"
cd "${0:A:h}/.." || exit 1
caffeinate -i python3 -u scripts/prepare_br_mac_worker.py 2>&1 | tee -a palco-br-stems-mac.log
