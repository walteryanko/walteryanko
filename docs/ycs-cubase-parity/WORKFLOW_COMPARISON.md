# Comparação por tarefas

Data: 2026-10-13. Base comprovada: 3822fa255bbadb3897658f174ddb61e6c9af1495 (dev.3). Implementação candidata: branch work/ycs-cubase-parity-20261013. Este documento distingue código de homologação.

| Tarefa | Base dev.3 | Incremento |
|---|---|---|
| Usar atalhos familiares | Poucos listeners soltos | Host central, presets e escopos |
| Cancelar arraste MIDI | PointerCancel salvava a alteração | Restauração sem commit |
| Duplicar e recortar notas | Botões e poucos gestos | Alt-drag, clipboard, tools e teclado |
| Arranjar áudio | Campos numéricos + botão Aplicar | Move/trim/slip/fades/mute diretos |
| Separar evento do projeto | Separação criava outro projeto | Seleção/combinação e inserção alinhada no atual |
| Rodar separador instalado | Modelo ausente dos recursos dev.3 | Modelo fixado no pacote e gate nativo obrigatório |
| Criar padrão/acorde | Compositor ou edição manual | Passos e graus geram MIDI real antes de inserir |

Os fluxos antigos de gravação, mixer, vocal, mastering, PCM e exportação foram preservados. O aceite integral de 21 passos continua parcial porque editores avançados e homologação física ainda faltam.
