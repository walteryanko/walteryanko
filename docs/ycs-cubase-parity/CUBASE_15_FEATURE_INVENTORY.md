# Inventário funcional Cubase 15 × YCS

Data: 2026-10-13. Base comprovada: 3822fa255bbadb3897658f174ddb61e6c9af1495 (dev.3). Implementação candidata: branch work/ycs-cubase-parity-20261013. Este documento distingue código de homologação.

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

## Escopo e versões

O catálogo abaixo cobre 50 áreas, com investigação mais profunda nos fluxos implementados. Não é uma prova de equivalência das 50 áreas. O manual marca WaveLab Go, grupos somadores em Folder Tracks, cópia ampliada de automação e presets de Chord Pads baseados em escalas como novidades de 15.0.20; esses itens não foram atribuídos a 15.0.5. A manutenção 15.0.10 foi anunciada em 27/01/2026; a 15.0.20 em 01/04/2026.

| Área | Estado YCS | Evidência no projeto recuperado | Diferença restante |
|---|---|---|---|
| Project Window | Parcial | App.tsx / MusicWorkspace.tsx | Workspace existente mantido; não é uma Project Window integral |
| Track List | Parcial | AudioArrangement.tsx | Áudio/MIDI visíveis; sem toda a hierarquia de pastas |
| Inspector | Parcial | App.tsx | Controles existentes; falta inspector unificado MIDI/áudio |
| Lower Zone | Parcial | workspace-layout.ts | Mixer existente; piano roll em workspace próprio |
| Right Zone | Parcial | workspace-layout.ts | Painéis existentes; sem MediaBay completo |
| Transport | Parcial | App.tsx / app.rs | Play, stop, seek, ciclo; sem punch/ASIO completo |
| Key Commands | Parcial ampliado | command-registry.ts / commands-react.tsx | Presets, captura, persistência JSON, conflitos, foco; sem macros/XML Cubase |
| Tool Modifiers | Parcial ampliado | pointer-engine.ts | Alt duplicar, Ctrl snap, Shift seleção; sem editor de modificadores |
| Mouse Interaction | Parcial ampliado | PianoRoll.tsx / AudioArrangement.tsx | Cancelamento transacional; seleção de clips individual |
| MIDI Editors | Parcial | MusicWorkspace.tsx | Edição e exportação reais; sem todos os controladores |
| Piano Roll | Parcial ampliado | PianoRoll.tsx | Ferramentas e clipboard interno; mute por nota ainda ausente |
| Drum Editor | Parcial | PatternComposer.tsx | Quatro linhas GM leves, sem editor de mapas completo |
| Pattern Editor | Parcial novo | pattern-engine.ts | 16 passos, velocity, probabilidade, ratchets, swing; sem chaining |
| Score Editor | Não encontrado | src/ | Sem notação convencional editável nesta árvore |
| Chord Track | Não encontrado | pattern-engine.ts | Gerador de acordes não equivale a uma pista harmônica |
| Chord Pads | Parcial novo | PatternComposer.tsx | Graus/inversões para inserir MIDI; sem trigger MIDI ao vivo |
| Expression Maps | Não encontrado | music-tools.ts / core/src/music.rs | Sem articulações/keyswitch lanes |
| MIDI Controllers | Parcial | core/src/music.rs | Bend, sustain e program; não MIDI 2.0 completo |
| Audio Editor | Parcial ampliado | AudioArrangement.tsx | Recorte, slip, fades e mute por evento |
| AudioWarp | Não encontrado | core/src/music.rs | Sem warp markers e time stretch profissional por evento |
| VariAudio | Parcial em outra experiência | core/src/vocal/ | YIN e processamento vocal; sem editor completo por notas/formantes |
| Audio Alignment | Parcial | core/src/vocal/timing.rs | Correlação de envelope/global; não fonemas ou warp |
| Stem Separation | Parcial ampliado | stem_studio.rs / separation/ | Integração por evento, seleção/combinação/mute/cache; qualidade A/B não medida |
| Direct Offline Processing | Parcial | core/src/music.rs / vocal/ | Gain/fades/clips em cache; sem rack reordenável por evento |
| Comping e Track Versions | Parcial | core/src/model.rs | Snapshots de projeto; sem lanes/comping de takes |
| Sampler Track | Não encontrado | core/src/music.rs | Instrumentos leves são síntese, não sampler completo |
| Drum Machine | Parcial | core/src/music.rs / PatternComposer.tsx | Síntese leve + passos; sem samples/hot swap |
| MixConsole | Parcial existente | App.tsx / core/src/dsp.rs | DSP real preservado; sem paridade total de console |
| Audio Routing | Parcial existente | core/src/project.rs | Roteamento/buses internos; sem VST/ASIO externo |
| Group Tracks | Parcial existente | core/src/project.rs | Buses de áudio; sem todas as funções de grupo |
| Folder Tracks | Não encontrado | core/src/model.rs | As stems são pistas, ainda sem folder visual |
| Automation | Parcial existente | core/src/model.rs / dsp.rs | Ações temporais reais; sem Touch/Latch completo |
| Modulators | Não encontrado | core/src/dsp.rs | Não há uma matriz geral de moduladores |
| VST Instruments | Não encontrado | src-tauri/Cargo.toml | Sem host VST3 comprovado |
| VST Effects | Não encontrado | src-tauri/Cargo.toml | Efeitos internos não são plugins VST3 |
| Plugin Management | Não encontrado | src/ | Sem scanner/sandbox de plugins comprovado |
| MediaBay | Não encontrado | src/ | Importador de arquivos não é MediaBay |
| Presets | Parcial ampliado | commands-react.tsx / workspace-layout.ts | Presets de teclado e layouts; sem biblioteca geral de presets |
| Exportação | Parcial existente | core/src/master_export.rs / encoded_export.rs | WAV/FLAC/MP3/MIDI; sem DAWproject |
| Mastering | Parcial existente | core/src/mastering/ | Loudness, true peak, cadeia e exportação preservados |
| Control Room | Não encontrado | src-tauri/src/playback.rs | Sem múltiplas salas/cues |
| MIDI Remote | Não encontrado | src-tauri/ | Sem mapeamento de controladores externos comprovado |
| Audio-to-MIDI | Não verificado integralmente | composer/ | Não foi validado como transcritor integrado à timeline |
| Tempo Detection | Parcial existente | core/src/analysis.rs | Estimativa; sem mapa de tempo variável |
| Markers | Parcial existente | core/src/model.rs | Seções; sem toda a navegação por markers do Cubase |
| Workspaces | Parcial existente | workspace-layout.ts | Persistência de layout e painéis já testada |
| Performance | Parcial existente | separation/src/hardware.rs | CPU/chunks/workers; Lenovo físico não disponível |
| Project Recovery | Parcial existente | core/src/project.rs | Persistência e recuperação existentes; gates de roundtrip |
| Templates | Não verificado | src/ | Sem catálogo integrado homologado |
| Recursos inteligentes | Parcial existente | composer/worker.py / app/music.rs | Golden somente leitura, agente tipado limitado, ACE-Step opcional/desabilitado |
