#!/usr/bin/env bash
set -euo pipefail

export PATH="$HOME/.local/bin:$PATH"
runtime="${XDG_DATA_HOME:-$HOME/.local/share}/palco/runtime"
mkdir -p "$runtime" "$HOME/.local/bin"
exec 9>"$runtime/check.lock"
flock -w 5 9
work=$(mktemp -d "$runtime/setup.XXXXXX")
trap 'rm -rf -- "$work"' EXIT

packages=()
for entry in curl:curl ffmpeg:ffmpeg ffprobe:ffmpeg nmcli:network-manager prlimit:util-linux; do
    command -v "${entry%:*}" >/dev/null || packages+=("${entry#*:}")
done
if [[ "${PALCO_REQUIRE_CAGE:-0}" == 1 ]] && ! command -v cage >/dev/null; then packages+=(cage); fi
if ldd "$HOME/.local/bin/karaoke" | grep -q 'libmpv.*not found'; then packages+=(libmpv2); fi
failed=0
if (( ${#packages[@]} )); then
    if ! sudo -n apt-get install -y --no-install-recommends "${packages[@]}"; then
        printf 'Instale os pacotes do sistema com sudo apt-get install %s\n' "${packages[*]}" >&2
        failed=1
    fi
fi

download() {
    curl --fail --silent --show-error --location --connect-timeout 6 --max-time 180 "$@"
}

install_youtube() {
    if [[ ! -x "$HOME/.local/bin/yt-dlp" ]]; then
        local release=https://github.com/yt-dlp/yt-dlp/releases/latest/download
        download "$release/yt-dlp" -o "$work/yt-dlp" || return
        download "$release/SHA2-256SUMS" -o "$work/sums" || return
        (cd "$work" && awk '$2=="yt-dlp" || $2=="*yt-dlp"' sums | sha256sum --strict -c -) || return
        install -m755 "$work/yt-dlp" "$HOME/.local/bin/yt-dlp" || return
    fi
    if ! command -v deno >/dev/null; then
        local arch
        case "$(uname -m)" in x86_64) arch=x86_64;; aarch64) arch=aarch64;; *) return 1;; esac
        download "https://github.com/denoland/deno/releases/latest/download/deno-$arch-unknown-linux-gnu.zip" -o "$work/deno.zip" || return
        "$runtime/spleeter/bin/python" -m zipfile -e "$work/deno.zip" "$work" || return
        install -m755 "$work/deno" "$HOME/.local/bin/deno" || return
    fi
}

install_separator() {
    if [[ ! -x "$runtime/spleeter/bin/spleeter" || ! -f "$runtime/spleeter/.ready" ]]; then
        if [[ ! -x "$runtime/bin/uv" ]]; then
            download https://astral.sh/uv/0.13.7/install.sh -o "$work/uv-install.sh" || return
            UV_UNMANAGED_INSTALL="$runtime/bin" sh "$work/uv-install.sh" || return
        fi
        "$runtime/bin/uv" venv --allow-existing --python 3.11 "$runtime/spleeter" || return
        "$runtime/bin/uv" pip install --python "$runtime/spleeter/bin/python" 'spleeter==2.4.2' || return
        "$runtime/spleeter/bin/python" -c 'import tensorflow, spleeter; assert tensorflow.__version__ == "2.12.1"' || return
        touch "$runtime/spleeter/.ready" || return
    fi
    if [[ ! -s "$runtime/models/2stems/model.index" || ! -s "$runtime/models/2stems/model.data-00000-of-00001" || ! -f "$runtime/models/2stems/.probe" ]]; then
        download https://github.com/deezer/spleeter/releases/download/v1.4.0/2stems.tar.gz -o "$work/2stems.tar.gz" || return
        mkdir -p "$runtime/models/2stems" || return
        tar -xzf "$work/2stems.tar.gz" -C "$runtime/models/2stems" checkpoint model.index model.data-00000-of-00001 model.meta || return
        touch "$runtime/models/2stems/.probe" || return
    fi
}

install_separator || { echo "Spleeter indisponível. O Palco pode tocar o áudio original." >&2; failed=1; }
install_youtube || { echo "Dependências da busca indisponíveis." >&2; failed=1; }
exit "$failed"
