# Estado do projeto

O Palco está em desenvolvimento para gabinetes Linux, com execução em janela no
macOS. O código inclui biblioteca local, fila persistente em SQLite, reprodução
via libmpv, letras sincronizadas, solo/batalha/dueto, análise de afinação,
configuração de som e controle opcional de fila pelo celular.

A CI Linux está configurada para testes Rust, compilação, abertura da janela em
Xvfb e reprodução de faixas com mídia sintética. Consulte as execuções da CI para
o resultado de cada commit; este documento não afirma que a CI já passou.

O funcionamento de microfones, retorno de áudio, encoder, Wi-Fi, inicialização
kiosk e aceleração de vídeo depende do hardware e da sessão do sistema. Valide-os
na máquina de destino. O perfil `pch-dual` é específico de placas compatíveis e
não é uma configuração universal de áudio.

A separação de voz pode produzir artefatos e requer programas e modelos externos.
A pontuação é recreativa. Serviços de letras e downloads dependem de rede,
disponibilidade externa e autorização para o conteúdo.

Favoritos, configuração completa de instalação, acessibilidade e medições de
latência/estabilidade em diferentes gabinetes ainda precisam de trabalho.
