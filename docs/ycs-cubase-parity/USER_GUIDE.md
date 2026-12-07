> Registro histórico das etapas anteriores. Para a continuação dev.8 de 2026-10-16, veja [WORKFLOW_DEV8.md](WORKFLOW_DEV8.md) e o inventário estático Cubase.

# Como testar a candidata

Data: 2026-10-13. Base comprovada: 3822fa255bbadb3897658f174ddb61e6c9af1495 (dev.3). Implementação candidata: branch work/ycs-cubase-parity-20261013. Este documento distingue código de homologação.

Release verificada nesta execução: [YCS Music DAW 1.0.0-dev.6](https://github.com/walteryanko/personal-composition-model/releases/tag/ycs-music-daw-1.0.0-dev.6). O workflow Windows passou; a avaliação física no Lenovo continua pendente.

1. Instale o Setup da release cujo workflow esteja aprovado. Use uma cópia de um projeto de teste para avaliar mudanças.
2. Em **Atalhos**, selecione **Cubase Pro 15 Compatible · parcial**. A configuração antiga é o padrão até essa escolha. Busque uma ação, clique na tecla, pressione a nova combinação; resolva conflitos antes de exportar o JSON.
3. Em Compose, adicione/escolha uma pista. Use 8 para desenhar, 1 para mover, Shift para ampliar seleção, Alt+arraste para duplicar, bordas para duração, Q para grid e J para snap. Escape cancela o arraste. Ctrl+C/X/V/D trabalha com o clipboard interno. Clique no roll para devolver o foco após editar um campo.
4. Em Patterns e acordes, ligue passos e configure velocity/probabilidade/ratchets/swing. Prepare, confira e insira. Os graus harmônicos geram MIDI; não são uma análise automática do seu DNA.
5. Em Arrange, importe áudio e selecione um evento. Arraste corpo/bordas/alças douradas para mover/recortar/fades. Ctrl+Alt arrasta a origem. 7 seleciona mute de evento; click aplica e undo restaura.
6. Abra Stem Separation Studio, escolha categorias/perfil, combinação e mute opcional. Separar usa a região selecionada e cria pistas alinhadas. Cancelar preserva a sessão. Ctrl+Z desfaz a inserção. Revise artefatos ao ouvir.
7. As pistas ficam disponíveis no mixer/Vocal Studio. Salve, reabra e exporte com os controles existentes. Registre falhas com versão, ação e projeto de reprodução sem dados privados.

Confira KNOWN_LIMITATIONS.md antes de interpretar esta candidata como substituição completa do Cubase.
