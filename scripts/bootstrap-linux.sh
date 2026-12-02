#!/usr/bin/env bash
# Instalação por usuário a partir do código-fonte publicado no GitHub.
set -euo pipefail

usage() {
    cat <<'HELP'
Uso: bash bootstrap-linux.sh [--ref TAG_OU_COMMIT] [--skip-extras]

Ubuntu 24.04+ ou Debian 13+, com sudo e internet.
Instala dependências via apt, Rust via rustup e o Palco em ~/.local/bin.
--ref          Versão, branch ou commit do repositório (padrão: main).
--skip-extras  Não baixa Spleeter/modelos nem ferramentas de busca.
HELP
}
ref=main
extras=()
while (( $# )); do
    case "$1" in
        --help|-h) usage; exit 0 ;;
        --ref)
            [[ $# -ge 2 && -n "$2" ]] || { echo 'Informe o valor de --ref.' >&2; exit 2; }
            ref=$2; shift 2 ;;
        --skip-extras) extras=(--skip-extras); shift ;;
        *) echo "Opção desconhecida: $1" >&2; usage >&2; exit 2 ;;
    esac
done
[[ "$ref" =~ ^[a-zA-Z0-9._/-]+$ && "$ref" != -* ]] || { echo 'Referência inválida.' >&2; exit 2; }
[[ "$(uname -s)" == Linux ]] || { echo 'Este instalador requer Linux.' >&2; exit 1; }
[[ "$(id -u)" != 0 ]] || { echo 'Execute como usuário normal, sem sudo; o instalador pedirá a senha quando necessário.' >&2; exit 1; }
[[ -r /etc/os-release ]] || { echo 'Distribuição não identificada.' >&2; exit 1; }
# Metadados fornecidos pela distribuição, não pelo download.
source /etc/os-release
case "${ID:-}:${VERSION_ID:-}" in
    ubuntu:*)
        dpkg --compare-versions "$VERSION_ID" ge 24.04 || { echo 'Requer Ubuntu 24.04 ou mais recente.' >&2; exit 1; } ;;
    debian:*)
        dpkg --compare-versions "$VERSION_ID" ge 13 || { echo 'Requer Debian 13 ou mais recente.' >&2; exit 1; } ;;
    *) echo 'Instalação automática disponível para Ubuntu 24.04+ e Debian 13+. Consulte a instalação manual no README.' >&2; exit 1 ;;
esac
command -v sudo >/dev/null || { echo 'Instale/configure sudo para esta conta antes de continuar.' >&2; exit 1; }
echo 'Instalando dependências do sistema (pode pedir sua senha sudo)…'
sudo -v
sudo apt-get update
sudo apt-get install -y --no-install-recommends \
    ca-certificates curl build-essential pkg-config libxkbcommon-dev libxkbcommon-x11-0 \
    libwayland-dev libgl1-mesa-dev libmpv-dev ffmpeg network-manager \
    alsa-utils pulseaudio-utils util-linux python3 cage xwayland

work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
fetch() {
    curl --proto '=https' --tlsv1.2 --fail --silent --show-error --location \
        --retry 3 --connect-timeout 20 "$1" -o "$2"
}
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$HOME/.local/bin:$PATH"
if ! command -v rustup >/dev/null; then
    echo 'Instalando Rust com rustup…'
    fetch https://sh.rustup.rs "$work/rustup-init.sh"
    sh "$work/rustup-init.sh" -y --profile minimal --default-toolchain stable --no-modify-path
fi
rustup toolchain install stable --profile minimal
# Seleciona stable apenas para esta instalação, sem trocar o padrão do usuário.
export RUSTUP_TOOLCHAIN=stable

echo "Baixando o Palco ($ref)…"
fetch "https://api.github.com/repos/sotinhoss/palco-karaoke/tarball/$ref" "$work/palco.tar.gz"
mkdir "$work/source"
tar -xzf "$work/palco.tar.gz" -C "$work/source" --strip-components=1
[[ -f "$work/source/Cargo.toml" && -f "$work/source/scripts/install-linux.sh" ]] || {
    echo 'O arquivo baixado não contém o código-fonte esperado.' >&2; exit 1;
}
echo 'Compilando o Palco; a primeira instalação pode demorar…'
bash "$work/source/scripts/install-linux.sh" "${extras[@]}"
printf '\nPara abrir na sessão gráfica:\n  %s/.local/bin/karaoke --windowed\n' "$HOME"
echo 'Para tela cheia, execute o mesmo comando sem --windowed.'
