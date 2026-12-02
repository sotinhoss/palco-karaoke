# Palco — karaokê para gabinete Linux

Aplicativo nativo em Rust e Slint para reproduzir vídeos locais, cantar com letras sincronizadas e jogar em modo solo, batalha ou dueto. O aplicativo usa SQLite para persistir fila, recordes e mapeamento do encoder.

## Instalação Linux em uma linha

Em **Ubuntu 24.04+ ou Debian 13+**, abra um terminal como usuário normal e execute:

```sh
bash -o pipefail -c 'curl -fsSL https://raw.githubusercontent.com/sotinhoss/palco-karaoke/main/scripts/bootstrap-linux.sh | bash'
```

É necessário ter `curl`, `sudo` configurado e internet. Se `curl` ainda não estiver
instalado, execute `sudo apt-get update && sudo apt-get install -y curl` primeiro.
O comando baixa e executa o instalador deste repositório; o arquivo precisa estar
publicado na branch `main` para a URL funcionar.

O instalador pede a senha de `sudo` para instalar os pacotes do sistema, instala
Rust estável pelo [rustup](https://rust-lang.org/install), baixa o código e compila
com `Cargo.lock`. Instala o aplicativo e os auxiliares em `~/.local/bin` e tenta
preparar Spleeter/modelos e ferramentas de busca. A compilação e os modelos podem
levar vários minutos e consumir alguns GiB; os downloads exigem internet.
Falhas nos recursos opcionais são informadas e permitem usar mídia local com o
áudio original. Para tentar esses recursos novamente: `~/.local/bin/palco-check`.

Depois, em uma sessão gráfica:

```sh
~/.local/bin/karaoke --windowed
```

Remova `--windowed` para tela cheia. O instalador não inicia nem reinicia o app,
não configura login automático e preserva a biblioteca e as configurações locais.
Para atualizar, feche o Palco e repita o comando de instalação.

Para instalar somente o aplicativo, sem baixar os recursos opcionais:

```sh
bash -o pipefail -c 'curl -fsSL https://raw.githubusercontent.com/sotinhoss/palco-karaoke/main/scripts/bootstrap-linux.sh | bash -s -- --skip-extras'
```

Para escolher uma tag ou commit, acrescente `--ref SUA_TAG_OU_COMMIT` depois de
`bash -s --`. Essa opção escolhe a versão do código compilado; para fixar também o
instalador, substitua `main` na URL pelo mesmo commit. No modo kiosk,
`palco-session` tenta preparar os recursos opcionais na inicialização.

## Instalação manual a partir do código

Com uma cópia do repositório, Rust estável (mínimo 1.88) e as dependências:

```sh
sudo apt-get update
sudo apt-get install -y build-essential pkg-config libxkbcommon-dev libxkbcommon-x11-0 libwayland-dev libgl1-mesa-dev libmpv-dev ffmpeg curl ca-certificates network-manager alsa-utils pulseaudio-utils util-linux python3
cargo test --locked --all-targets
bash scripts/install-linux.sh
```

Para outros sistemas Linux, adapte os pacotes à distribuição. O instalador
automático oferece suporte aos sistemas indicados acima; sua execução completa
em uma máquina Linux limpa ainda precisa ser validada.

## Uso e configuração

Em uma sessão gráfica, execute `~/.local/bin/karaoke --windowed` e use setas, Enter, Esc, S e Q. Sem `--windowed`, abre em tela cheia. Use `scripts/demo.sh` para criar mídia de teste original. O vídeo tem um tom de 440 Hz e a faixa alternativa tem 220 Hz para testar a troca de áudio. Para importar mídia autorizada, copie os arquivos para `${XDG_DATA_HOME:-$HOME/.local/share}/palco/musicas` antes de abrir a biblioteca. Nomeie como `Artista - Música.ext` para a busca de letras. Um arquivo `.lyricsfile.yaml` ou `.lrc` com o mesmo nome base funciona offline.

Na biblioteca, pressione o botão 1 para escolher um modo ou o botão 4 para adicionar à fila. Durante a música, o botão 1 pausa, o 2 encerra e o 4 alterna o áudio quando houver instrumental, cima/baixo alteram o volume e esquerda/direita corrigem o tempo das letras. Selecione uma música antes de usar os comandos de preparação e busca de letra em Diagnóstico. A separação pode deixar artefatos.

Para configurar os botões físicos, escolha o nó do encoder dedicado em `/dev/input/by-id/` e conceda acesso a ele com uma regra udev específica. O aplicativo assume controle exclusivo do nó. Execute `~/.local/bin/karaoke --input CAMINHO`. A primeira execução pede os oito botões em ordem. Use `--remap` para repetir com outro encoder. As direções devem chegar como eventos de botão do evdev.

O instalador inclui `palco-session`. Em Linux com Cage, configure o gerenciador de login para iniciar esse comando em uma sessão da conta do gabinete com PAM/logind e login automático. Em um desktop existente, use esse mesmo comando no início da sessão gráfica. O instalador mantém essa configuração de login sob controle do administrador da máquina.

Configure `~/.config/palco/kiosk.conf` como arquivo privado da conta do gabinete, com permissões 600. O arquivo é carregado como script Bash.

```sh
export PALCO_ENCODER='/dev/input/by-id/SEU-ENCODER-event-joystick'
# Defina PINs próprios antes de habilitar o painel.
export PALCO_ADMIN_PIN='SEU_PIN_ADMIN'
export PALCO_MIC_1='plughw:CARD=Mic1,DEV=0'
export PALCO_MIC_2='plughw:CARD=Mic2,DEV=0'
export PALCO_MOBILE_BIND='192.168.1.25:8480'
export PALCO_MOBILE_PIN='SEU_PIN_MOBILE'
```

Use seus próprios PINs. Configure dois dispositivos ALSA independentes para os modos de dois jogadores. Use monitoramento direto da interface de áudio para ouvir as vozes. O painel do celular é opcional e precisa do IP da interface local. Em Diagnóstico → Rede, leia o QR Code, busque na biblioteca local e consulte ou adicione à fila com o PIN. Para configurar Wi-Fi, selecione uma rede WPA pessoal e digite a senha pelo gabinete. A conta precisa da autorização local do NetworkManager.

O cache de downloads é limpo na inicialização quando excede 20 GiB, com proteção para itens da fila. Altere o limite em bytes via `PALCO_CACHE_BYTES`. Feche o aplicativo antes de copiar a pasta de dados para backup. Para atualizar uma cópia local, reinstale com `scripts/install-linux.sh`. Para recuperar, reinstale o executável e recoloque a pasta de dados com o aplicativo fechado. Mensagens de falha de processos auxiliares são escritas no stderr da sessão.

Consulte [o estado do projeto](docs/STATUS.md) para limitações e [o guia de contribuição](CONTRIBUTING.md) para desenvolvimento.


## Teste no macOS

Instale Rust estável, Homebrew e as dependências com `brew install mpv ffmpeg pkgconf`. Execute `scripts/test-macos.sh` para abrir o Palco em janela com uma música de demonstração. Os dados do teste ficam em `.palco-mac`. Use as setas, Enter, Esc, S e Q.

Para usar um microfone, liste as entradas com `ffmpeg -f avfoundation -list_devices true -i ""` e execute `PALCO_MIC_1=0 scripts/test-macos.sh`, substituindo 0 pelo índice da entrada de áudio. Autorize o acesso ao microfone no macOS quando solicitado. Para dois jogadores, defina também `PALCO_MIC_2` com o índice de outra entrada.

O Palco prepara o instrumental em segundo plano ao baixar, selecionar ou enfileirar uma música. Se a preparação terminar durante a reprodução, a faixa estará disponível na próxima vez que a música for iniciada. No Mac, a separação usa Demucs. Instale o separador em um ambiente isolado com `uv tool install --python 3.11 --with numpy --with soundfile --with torch==2.8.0 --with torchaudio==2.8.0 demucs==4.0.1`. A primeira execução baixa o modelo.

## Gabinete Debian com entradas rosa e azul

Para o perfil PCH, adicione `export PALCO_AUDIO_PROFILE=pch-dual` ao `kiosk.conf`, com `PALCO_MIC_1=plughw:CARD=PCH,DEV=0` e `PALCO_MIC_2=plughw:CARD=PCH,DEV=2`. O iniciador fixa rosa traseira no primeiro conversor e azul no segundo e desativa a troca automática de portas do PulseAudio durante a sessão. Requer `alsa-utils` e `pulseaudio-utils`.

No Linux, o retorno dos microfones permanece ativo enquanto o programa estiver aberto, inclusive nos menus, via `paplay` na saída selecionada, com volume próprio em Configuração → Som e limitação de picos. O retorno preserva todos os blocos de áudio; a análise de notas usa uma fila própria e não bloqueia a voz. O microfone 1 usa o símbolo laranja de seis pontas na calibração e no placar.

Em **Configuração → Som**, ajuste música, cada microfone e efeitos separadamente com esquerda/direita. Escolha também a saída, o estilo dos efeitos (Arcade, Suave, Clássico) e o perfil (Equilibrado, Voz, Graves). Enter/botão 1 testa o efeito. Os ajustes ficam em `audio.json`, junto aos dados do aplicativo. Os botões físicos de volume alteram o volume geral; os controles desta tela alteram cada fonte.


No gabinete PCH, `audio.json` pode habilitar `direct_monitor` com os ajustes `direct_trim_db` por entrada. O retorno analógico da placa preserva a voz; a captura do aplicativo permanece ativa para afinação e pontuação. Os volumes dos microfones controlam os mixers Rear Mic/Line. Ao escolher outra saída, o programa desativa esse caminho e usa o retorno por software. O perfil selecionado atua na música. O equilíbrio aprovado neste gabinete usa trims de 0 dB e −6 dB, com volumes em 80%.

A opção **Ruído nas pausas** aplica atenuação leve de até 3 dB somente no silêncio, com abertura no próximo bloco de 16 ms e fechamento em dois pequenos passos após a pausa. Não é remoção espectral de ruído durante a voz. No retorno direto, atua nos volumes analógicos da placa e não adiciona processamento à voz.


## Código aberto

O código do Palco é distribuído sob [GNU GPLv3](LICENSE), identificador
`GPL-3.0-only`. Ao distribuir o aplicativo, disponibilize também o código-fonte
correspondente e preserve os avisos das dependências. Consulte
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) para os componentes externos.

Este repositório não inclui músicas, vídeos, letras de terceiros, catálogos de
produção nem modelos de separação. Use mídia própria ou com autorização.
A demonstração de `scripts/demo.sh` gera mídia sintética localmente com FFmpeg.

Para relatar problemas de segurança, siga [SECURITY.md](SECURITY.md).
Os scripts de biblioteca em lote e suas variáveis estão descritos em
[docs/LIBRARY_TOOLS.md](docs/LIBRARY_TOOLS.md).
