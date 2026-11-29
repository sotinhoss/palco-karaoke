# Palco — Arcade After Dark

O Palco é um fliperama musical de sala. A identidade combina o letreiro de um gabinete clássico, cartões com peso visual e placares de jogo. A interface foi pensada para leitura a alguns metros da TV e navegação com uma cruz direcional.

| Cor | Uso |
| --- | --- |
| Azul-noite `#0B111B` | Fundo e bordas do vídeo |
| Petróleo `#162334` / `#203247` | Painéis e seleção |
| Marfim `#FFF5DF` | Texto principal |
| Cinza azulado `#B6C5CE` | Texto auxiliar |
| Ouro `#FFD54A` | Foco, palavra cantada e destaque do placar |
| Turquesa `#52E4D1` | Progresso e jogador 1 |
| Coral `#FF785E` | Jogador 2 e detalhes do letreiro |
| Rosa de erro `#FF737A` | Erros e feedback negativo |

## Telas

- **Início:** letreiro compacto Palco, dois cartões grandes para Biblioteca e Busca, e uma faixa de fila com a próxima música. Diagnóstico fica em um comando secundário.
- **Biblioteca e resultados da busca:** grade de três colunas com miniaturas, título, duração quando conhecida e selos de letra. Contorno dourado identifica a faixa ativa.
- **Busca:** teclado QWERTY navegável e entrada por teclado físico. Enter confirma a opção ou envia a consulta digitada.
- **Fila e modo de jogo:** ações legíveis e foco único. A fila informa o próximo hit no menu inicial.
- **Performance:** clipe em primeiro plano, afinação acima da letra, placares nas bordas e feedback breve por frase. O rodapé se compacta quando a música está sem letra.
- **Resultado:** três placas animadas para cantor original, partida e recorde. A partida recebe o destaque dourado.
- **Calibração e diagnóstico:** controles de ganho e sensibilidade, nível dos microfones e opções de manutenção.

## Navegação e movimento

As setas movimentam o foco, Enter / 5 confirma, Esc / 6 volta, S / 7 abre a busca e Q / 8 abre a fila ou alterna áudio durante a música. Os cartões de menu usam um marcador textual junto ao foco dourado. A navegação mantém a seleção anterior ao voltar.

Use tipografia sans-serif local com identificadores compactos de tela e letras cantadas de alto contraste. O menu mantém margem aproximada de 5% na dimensão menor. A identidade é feita com superfícies, bordas, degradês estáticos e animações breves. A interface roda em Slint e os vídeos em libmpv.

## Próximas etapas

Validar leitura e overscan em TVs de 720p e 1080p. A referência visual também sugere filtros e favoritos, contagem regressiva e opção de reduzir movimento. Esses itens são propostas para etapas futuras.
