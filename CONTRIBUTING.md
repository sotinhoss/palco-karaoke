# Contribuindo com o Palco

Abra uma issue para discutir mudanças grandes. Para correções pequenas, envie um
pull request explicando o problema, o comportamento resultante e como validou.
Use português ou inglês.

## Ambiente de desenvolvimento

Instale Rust estável (mínimo 1.88), um compilador C, pkg-config e libmpv.
As dependências por sistema estão no [README](README.md). O aplicativo tem como
alvos Linux e macOS; evdev, ALSA e NetworkManager exigem Linux.

```sh
cargo test --locked --all-targets
cargo build --locked
```

Mantenha `Cargo.lock` versionado. Mudanças de interface ficam em
`ui/cabinet.slint`; lógica e integrações em `src/`; ferramentas de instalação e
biblioteca em `scripts/`. Siga o estilo do arquivo editado e mantenha a navegação
por teclado/encoder funcional ao alterar controles de mouse.

Para verificar scripts sem executar instalações ou downloads:

```sh
bash -n scripts/bootstrap-linux.sh scripts/install-linux.sh scripts/check-linux.sh scripts/kiosk-session.sh scripts/audio-pch.sh scripts/demo.sh scripts/test-macos.sh
python3 -m compileall -q scripts
python3 -m unittest discover -s scripts/tests -v
```

A CI Linux compila, executa os testes e verifica a abertura da janela em Xvfb e
as faixas de áudio com mídia sintética. Uma aprovação de CI não comprova latência,
qualidade de áudio, encoder físico nem comportamento no gabinete. Informe o
sistema e o hardware de qualquer teste manual.

## Conteúdo das contribuições

Não envie credenciais, PINs reais, caminhos pessoais, catálogos de produção,
logs de usuários, músicas ou letras sem autorização de redistribuição. Prefira
fixtures mínimas e sintéticas. Não adicione modelos ou binários de terceiros.

Ao contribuir, você concorda que sua contribuição seja distribuída sob a
licença GPL-3.0-only do projeto. Preserve os avisos de código de terceiros e
documente a origem e a licença de novos assets e dependências.

Interaja com respeito: descreva problemas concretos, aceite revisões técnicas e
não publique dados pessoais de outras pessoas.
