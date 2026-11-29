# Ferramentas de biblioteca

O aplicativo funciona com arquivos locais sem os utilitários de lote. Para
começar, use `scripts/demo.sh` ou uma pasta de mídia autorizada com
`karaoke --library /caminho/da/biblioteca`.

## Catálogos e preparação em lote

Os catálogos não são distribuídos. `scripts/match_catalog.py --help` descreve a
entrada CSV e a saída JSON para quem possui conteúdo autorizado. O downloader
espera registros com `catalog.Artist`, `catalog.Title`, `youtube.id`,
`youtube_url`, `timing` e `lrclib` (com `lyricsfile` ou `syncedLyrics`).

```sh
export PALCO_LIBRARY='/caminho/da/biblioteca'
export PALCO_CATALOG='/caminho/do/br-mycatalog.json'
python3 scripts/download_br_library.py --status
# Inicia downloads autorizados; requer yt-dlp e FFmpeg:
python3 scripts/download_br_library.py
# Requer Spleeter, FFmpeg e compilador C:
python3 scripts/prepare_br_library.py --library "$PALCO_LIBRARY" --jobs 2
```

Crie a pasta da biblioteca antes de baixar. Sem `PALCO_LIBRARY`, o destino é
`${XDG_DATA_HOME:-$HOME/.local/share}/palco/musicas`. Sem `PALCO_CATALOG`, a entrada
é `br-mycatalog.json` na raiz do projeto. A preparação espera esse nome de catálogo
também dentro da biblioteca. `--wait-for-volume` pressupõe uma biblioteca na raiz
de um volume montado. No macOS, os atalhos `.command` herdam essas variáveis;
`PALCO_STEMS_JOBS` define a concorrência (padrão 2).

## Preparação distribuída experimental

`palco_stems_panel.py`, `palco_stems_remote.py` e `prepare_br_mac_worker.py` são
ferramentas auxiliares experimentais para um ambiente administrado. Não são
instaladas pelo instalador principal.

No Linux, configure `PALCO_MOUNT_POINT` (padrão `/media/palco-library`), contendo a
pasta `Palco-Library`. Se necessário, `PALCO_VOLUME_UUID` permite localizar o
volume por UUID. No Mac, `PALCO_SSH_HOST` aponta para um alias no seu próprio
`~/.ssh/config` (padrão `palco-linux`). O worker espera os scripts remotos em
`~/.local/share/palco/preparacao`; configure a autenticação SSH fora do repositório.
Leia os scripts antes de usá-los: atribuem filas, transferem áudio e escrevem na
biblioteca. Não há configuração automática de SSH ou montagem de discos.

## Arquivos privados

O `.gitignore` preserva fora do Git catálogos locais, logs, mídia, bancos,
ambientes Python, dados de teste, `PROGRESSO.md` e um script de provisionamento
específico do gabinete original. Nenhum deles é necessário para compilar o app.
Não use `git add -f` para incluí-los na distribuição pública.
