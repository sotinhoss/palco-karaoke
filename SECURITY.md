# Segurança

O Palco está em desenvolvimento. Correções de segurança são feitas na versão
mais recente do código; não há manutenção separada de versões antigas.

Se o repositório estiver no GitHub, use **Security → Advisories → Report a
vulnerability**, quando disponível. Não publique uma vulnerabilidade explorável,
credenciais ou dados pessoais em issues. Se o canal privado não estiver
habilitado, abra somente uma issue pedindo um canal privado, sem os detalhes.

No relato privado, inclua versão/commit, sistema operacional, passos mínimos de
reprodução, impacto e configuração relevante sem segredos.

## Configuração

- O painel móvel usa HTTP e foi projetado para uma rede local confiável. O PIN
  não substitui TLS nem controles de acesso de rede. Não exponha sua porta à
  internet.
- `kiosk.conf` é executado como Bash pela conta do gabinete. Mantenha-o privado
  (`chmod 600`) e use PINs próprios.
- Os utilitários de instalação podem baixar executáveis e modelos e solicitar
  instalação de pacotes. Revise-os antes de executar em outra máquina.
- Não versione o banco local, logs, credenciais SSH ou arquivos de ambiente.
