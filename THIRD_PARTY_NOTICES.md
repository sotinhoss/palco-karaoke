# Componentes e conteúdo de terceiros

A licença do Palco cobre o código do projeto. Dependências, programas externos,
modelos e conteúdo importado conservam suas próprias licenças e condições.

| Componente | Uso | Referência |
| --- | --- | --- |
| Slint 1.13.1 | Interface e compilador de UI; opção GPLv3 para esta distribuição | [Licença da versão utilizada](https://github.com/slint-ui/slint/blob/v1.13.1/LICENSE.md) |
| libmpv | Reprodução pela ponte C | [Licenciamento mpv](https://github.com/mpv-player/mpv/blob/master/Copyright) |
| FFmpeg | Conversão, captura e mídia sintética | [Licenças e configuração de build](https://ffmpeg.org/legal.html) |
| yt-dlp | Downloads opcionais | [Licença](https://github.com/yt-dlp/yt-dlp/blob/master/LICENSE) |
| Spleeter | Separação opcional no Linux | [Projeto e licença](https://github.com/deezer/spleeter) |
| Demucs | Separação opcional no macOS | [Projeto e licença](https://github.com/facebookresearch/demucs) |
| LRCLIB | Consulta opcional de letras | [Serviço](https://lrclib.net) |

As dependências Rust diretas estão em `Cargo.toml`; as versões transitivas
resolvidas estão em `Cargo.lock`. Consulte as licenças dos pacotes dessas versões
antes de redistribuir binários. A tabela não substitui os avisos de cada pacote.
Em especial, a configuração de build de libmpv e FFmpeg pode alterar as obrigações
de distribuição. Modelos baixados por ferramentas também precisam de análise
própria caso sejam redistribuídos.

Nenhum catálogo de produção, letra, música, vídeo ou peso de modelo faz parte da
distribuição deste repositório. O acesso a um serviço ou URL não concede por si só
permissão de redistribuir seu conteúdo. Para adicionar novos assets, registre a
origem e a licença neste documento ou em um aviso junto ao arquivo.
