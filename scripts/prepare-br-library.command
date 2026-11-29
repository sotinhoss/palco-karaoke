#!/bin/zsh
set -o pipefail
export PATH="/opt/homebrew/bin:/usr/local/bin:$PATH"
cd "${0:A:h}/.." || exit 1
jobs=${PALCO_STEMS_JOBS:-2}
if [[ -r palco-br-stems-jobs.txt ]]; then jobs=$(<palco-br-stems-jobs.txt); fi
caffeinate -i python3 -u scripts/prepare_br_library.py --jobs "$jobs" 2>&1 | tee -a palco-br-stems.log
