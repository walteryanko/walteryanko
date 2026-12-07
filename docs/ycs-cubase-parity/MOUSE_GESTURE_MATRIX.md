# Mouse: transações e limites

Data: 2026-10-13. Base comprovada: 3822fa255bbadb3897658f174ddb61e6c9af1495 (dev.3). Implementação candidata: branch work/ycs-cubase-parity-20261013. Este documento distingue código de homologação.

| Operação | MIDI | Áudio | Contrato |
|---|---|---|---|
| Seleção | Click/Shift/marquee | Evento único | Respeita foco |
| Move | Grupo de notas | Clip | Grid ou Ctrl para livre |
| Alt+drag | Cópias independentes | Cópia de clip | Não altera original |
| Borda esquerda/direita | Beat/duração | Offset/start/duração | Limites válidos |
| Fade handles | Não aplicável | In/out | Envelopes limitados ao evento |
| Ctrl+Alt+drag | Sem contrato extra | Slip do conteúdo | Adaptado e documentado |
| Escape / PointerCancel / perda de captura | Rollback | Rollback | Nunca chama commit |
| Roda / botão central | Scroll / pan | Scroll da região | Ctrl+roda zoom MIDI |
| Duplo clique | Edição direta no roll | Abre MIDI/controles de clip | Sem Sample Editor completo |
| Botão direito | Menu contextual no Cubase preset | Menu contextual | YCS Default preserva erase MIDI legado |

Um pointer-up válido cria no máximo uma gravação de notas/clips. Click sem movimento não cria versão. Grupo MIDI preserva intervalos ao alcançar limites. Sem prometer multisseleção de clips, comp tool, stretch, drag entre pistas ou modificadores configuráveis nesta entrega.

Resultado Windows da dev.6: o conjunto Chromium de gestos/foco/presets passou no [run 38429940133](https://github.com/walteryanko/personal-composition-model/actions/runs/38429940133). O harness verifica a interação; os E2E empacotados verificaram separadamente o estado, áudio e persistência reais.

Conferência local em Chromium: Escape/pointercancel, Alt+drag, notas preservadas, foco de input/modal, teclas de ferramentas, bloqueio de pista, copiar/colar de áudio com identidade da fonte: PASS. Harness sem áudio; não substitui E2E nativo.

Regressões adicionais da dev.6: seleção do segundo evento ao trocar de pista mantém clip_id; selecionar MIDI não separa áudio de outra pista; Ctrl+Z durante drag cancela o gesto; apagar por botão direito no preset YCS pode ser cancelado; busca por tecla pressionada usa correspondência exata. Passaram no navegador local.
