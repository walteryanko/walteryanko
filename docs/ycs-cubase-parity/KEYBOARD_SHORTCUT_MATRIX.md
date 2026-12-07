> Registro histórico das etapas anteriores. Para a continuação dev.8 de 2026-10-16, veja [WORKFLOW_DEV8.md](WORKFLOW_DEV8.md) e o inventário estático Cubase.

# Teclado: contratos e limites

Data: 2026-10-13. Base comprovada: 3822fa255bbadb3897658f174ddb61e6c9af1495 (dev.3). Implementação candidata: branch work/ycs-cubase-parity-20261013. Este documento distingue código de homologação.

| Tecla no preset Cubase | Ação YCS | Contexto / diferença |
|---|---|---|
| Espaço / Enter / Num0 | Play-pause / play / stop | Campo de texto e diálogo bloqueiam comandos |
| Ctrl+S / Ctrl+Z / Ctrl+Shift+Z | Save / undo / redo | Backend existente |
| Ctrl+C/X/V/D | Copiar/recortar/colar/duplicar | Clipboard interno de notas ou clips, por editor |
| Ctrl+A / Ctrl+Shift+A / Delete | Seleção e exclusão | MIDI; clips têm seleção individual |
| Alt+X / Q / J | Split no cursor / quantizar / snap | Q MIDI; start/length conforme grid YCS |
| 1/2/3/4/5/6/8/9/0 | Seleção/região/corte/união/erase/zoom/draw/play/baqueta | MIDI; conjunto menor no áudio |
| 7 | Mute de evento | Áudio; mute individual MIDI ainda ausente |
| F9/F10 | Ferramenta anterior/próxima | Apenas ferramentas implementadas do MIDI |
| G/H | Zoom horizontal | Piano roll e arranjo |
| P / Num1 / Num2 / Num/ | Locators / esquerda / direita / cycle | Limites válidos do projeto |
| M / S | Mute / solo da pista | Workspace musical com foco |
| Num* | Gravar/finalizar take | Workspace Record |
| F2 / F3 | Focar transporte / abrir mixer | F2 é adaptação; não painel flutuante equivalente |
| Ctrl+E | Abrir editor | Seleção de evento no arranjo |

YCS Default mantém atalhos anteriores e precisa de escolha explícita para Cubase. User Custom copia o preset ativo, detecta conflitos e salva versão 1 em localStorage. Importação/exportação JSON própria; não XML Steinberg. `KeyboardEvent.code` distingue numpad e fileira superior; `key:` permite teclas lógicas, incluindo ç. AltGr, IME, dead keys e repetições destrutivas são bloqueados. Sem afirmar teste em teclado ABNT2 físico.

Testes: scripts/test-music-ux.mjs. Evidência browser: scripts/verify-music-ui.mjs, cujo resultado deve ser consultado no relatório QA.

Resultado Windows da dev.6: 35 testes Node e o conjunto Chromium de gestos/foco/presets passaram no [run 38429940133](https://github.com/walteryanko/personal-composition-model/actions/runs/38429940133). Continua sem teste de ABNT2 físico.

## Referências primárias consultadas

- Manual oficial: https://www.steinberg.help/r/cubase-pro/15.0/en
- Ferramentas: https://www.steinberg.help/r/cubase-pro/15.0/en/cubase_nuendo/topics/key_commands/key_commands_tool_category_c.html
- Edição: https://www.steinberg.help/r/cubase-pro/15.0/en/cubase_nuendo/topics/key_commands/key_commands_edit_category_c.html
- Transporte: https://www.steinberg.help/r/cubase-pro/15.0/en/cubase_nuendo/topics/key_commands/key_commands_transport_category_c.html
- Quantização: https://www.steinberg.help/r/cubase-pro/15.0/en/cubase_nuendo/topics/key_commands/key_commands_quantize_category_c.html
- Duplicação MIDI: https://www.steinberg.help/r/cubase-pro/15.0/en/cubase_nuendo/topics/midi_editors/midi_editors_notes_duplicating_and_repeating_c.html
- Stems: https://www.steinberg.help/r/cubase-pro/15.0/en/cubase_nuendo/topics/audio_functions/audio_functions_stem_separation_r.html
- Novidades separadas por versão: https://www.steinberg.help/r/cubase-pro/15.0/en/cubase_nuendo/topics/new_features/new_features.html
- Release notes: https://www.steinberg.net/cubase/release-notes/15/

O manual online é atualizado dentro da família 15.0. A leitura não comprova individualmente o comportamento binário de 15.0.5. Nenhum atalho personalizado do usuário foi fornecido. Não foi executada uma instalação licenciada de Cubase nesta sessão.

Conferência local em Chromium: Escape/pointercancel, Alt+drag, notas preservadas, foco de input/modal, teclas de ferramentas, bloqueio de pista, copiar/colar de áudio com identidade da fonte: PASS. Harness sem áudio; não substitui E2E nativo.

Regressões adicionais da dev.6: seleção do segundo evento ao trocar de pista mantém clip_id; selecionar MIDI não separa áudio de outra pista; Ctrl+Z durante drag cancela o gesto; apagar por botão direito no preset YCS pode ser cancelado; busca por tecla pressionada usa correspondência exata. Passaram no navegador local.
