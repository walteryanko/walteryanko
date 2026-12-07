# Cobertura funcional e de importação de comandos — dev.8

Esta matriz cobre o inventário estático do preset fornecido no Drive, comparado ao adaptador YCS do commit `1981f252cce47952de3437e685133093eb63a997`. Não é uma execução ou auditoria completa de Cubase licenciado. O preset é **Pro Tools Key Commands**, não o padrão do Cubase.

O arquivo contém **43 categorias e 1.337 entradas**. Entradas incluem preferências, identificadores de plugins e macros; sua quantidade não mede funcionalidades utilizáveis nem a porcentagem de uma DAW implementada. O adaptador encontra **52 entradas com mapeamento**, das quais **49 têm teclas neste arquivo**. Há **131 entradas com teclas sem mapeamento**.

O importador de produção foi efetivamente executado com o arquivo completo em Chromium: **aceito, 49 ações atribuídas, 131 comandos sem equivalente, 3 teclas não reconhecidas**. A contagem de ações inclui Escape de segurança e une aliases da mesma ação; portanto não é contagem de entradas XML. Não há execução de macros. A importação substitui o mapa ativo: funções sem tecla importada permanecem acessíveis pela interface ou por atribuição manual. Evidência: `evidence/CUBASE_XML_IMPORT_DEV8.json`.

`Mapeadas` significa correspondência de nome no adaptador, não validação comportamental de cada ação do Cubase. A coluna de resultado identifica o que realmente existe na YCS; uma decisão se aplica ao subconjunto descrito.

| Categoria no XML | Entradas | Mapeadas | Com tecla, sem mapa | Decisão | Resultado e limite YCS |
|---|---:|---:|---:|---|---|
| Preferences | 114 | 0 | 1 | PRESERVE | Preferências YCS, workers adaptativos e perfis visuais; opções internas do Cubase não são transferidas. |
| Edit | 95 | 17 | 14 | ADAPT | Edição não destrutiva e undo/redo; seleção de áudio na mesma pista, clipboard entre fontes ainda ausente. |
| Mixer | 60 | 0 | 1 | PRESERVE | Console YCS de buses/sends/automação preservado. Comandos globais de MixConsole não foram reproduzidos integralmente. |
| Devices | 20 | 1 | 5 | ADAPT | F3 abre o mixer existente; múltiplas MixConsoles, conexões remotas e host VST/CLAP permanecem pendentes. |
| Media | 34 | 0 | 2 | PRESERVE | Importação e fontes originais imutáveis. Pool/MediaBay e versões de mídia não implementados. |
| MIDI Quantize | 13 | 0 | 0 | ADAPT | Grade e quantização próprias no editor; comandos de seleção de resolução desse XML não mapeados. |
| Set Insert Length | 10 | 0 | 0 | DEFER | Comprimento de notas editável; conjunto global de comandos de inserção ainda ausente. |
| Beat Designer | 5 | 0 | 0 | DEFER | Composição por padrões saiu da interface; extração futura para plugin, sem implementação nova neste patch. |
| Arranger | 5 | 0 | 0 | DEFER | Timeline YCS não equivale a Arranger Track com cadeias e repetições. |
| Transport | 117 | 11 | 48 | ADAPT | Transporte único, cursor, ciclo e locators. Punch, pre-count e sync externo não incorporados. |
| Zoom | 38 | 5 | 5 | ADAPT | Zoom horizontal, seleção e projeto inteiro; presets de zoom completos pendentes. |
| Nudge | 16 | 2 | 4 | ADAPT | Movimento pela grade da YCS; não promete todos os modos de borda/range do Cubase. |
| Scores Statusbar | 9 | 0 | 0 | DEFER | Notação/diagramação não implementadas na DAW; sem importar fontes, símbolos ou código proprietário. |
| Score Functions | 85 | 0 | 0 | DEFER | Notação/diagramação não implementadas na DAW; sem importar fontes, símbolos ou código proprietário. |
| File | 36 | 4 | 5 | PRESERVE | Sessão YCS, save/reopen, MIDI e áudio existentes. Nenhum leitor de projeto CPR ou conversão de formato Cubase. |
| Navigate | 13 | 0 | 8 | ADAPT | Seleção comum e busca de pista; navegação genérica do XML não transposta automaticamente. |
| Preset | 3 | 0 | 0 | PRESERVE | Presets YCS de atalhos/layout mantidos. Presets proprietários de plugins não importados. |
| Project | 30 | 0 | 9 | PRESERVE | Gerenciamento da sessão YCS preservado; não se importa o modelo de projeto Cubase. |
| AddTrack | 15 | 0 | 1 | ADAPT | Áudio por importação/take, MIDI manual e buses pelo console. Catálogo completo de tipos de pista pendente. |
| Editors | 3 | 0 | 3 | ADAPT | Editor inferior e zonas persistentes; atalhos do registro YCS, sem equivalência integral das três entradas XML. |
| Inspector | 11 | 0 | 0 | PRESERVE | Inspector YCS com gain/pan/processamento; navegação por todas as seções do Cubase não implementada. |
| Audio | 32 | 0 | 3 | ADAPT | Clip gain, trim/slip/fades/split e source preservation. Strip silence, comping e crossfades avançados pendentes. |
| Hitpoints | 7 | 0 | 0 | DEFER | Detecção/edição de hitpoints e criação de slices não implementadas neste patch. |
| Audio Realtime Processing | 4 | 0 | 0 | DEFER | Warp e quantização elástica não incorporados sem validação de qualidade sonora. |
| MIDI | 61 | 0 | 1 | PRESERVE | Piano roll, edição, quantização, transpose e MIDI I/O em arquivos; funções avançadas não equivalentes ao catálogo inteiro. |
| Sample Editor | 8 | 0 | 0 | ADAPT | Editor de evento YCS e acesso ao StemPilot; sem reprodução de VariAudio ou warping. |
| Tool | 33 | 12 | 0 | ADAPT | Ferramentas dependem do editor; range/glue/draw/drum são contextuais, não fingem operar em contextos sem suporte. |
| Automation | 36 | 0 | 2 | PRESERVE | Read/bypass e curvas do console preservados. Write/Touch/Latch e automação de plugins continuam pendentes. |
| Control Room | 43 | 0 | 0 | DEFER | Sem novo Control Room, cue mixes, monitor correction ou talkback. |
| Import | 1 | 0 | 0 | DEFER | Esta categoria contém OMF; sem parser OMF. Importação WAV/FLAC/MP3/MIDI é funcionalidade separada. |
| Export | 1 | 0 | 0 | DEFER | Esta categoria contém OMF; não confundir com exportação WAV/FLAC/MP3 da YCS. |
| Process Project Logical Editor | 36 | 0 | 0 | DEFER | Sem importação/execução de presets lógicos de projeto. |
| Process | 15 | 0 | 0 | ADAPT | Gain e fades YCS não destrutivos; pipeline de processos offline Cubase não importado. |
| Process Plug-in | 207 | 0 | 0 | DEFER | 207 identificadores no XML não comprovam plugins instalados, licenciados ou funcionais. Nenhum plugin copiado. |
| Analyze | 2 | 0 | 0 | PRESERVE | Medições/análise YCS existentes preservadas; não se afirma equivalência algorítmica. |
| Process Logical Preset | 40 | 0 | 0 | DEFER | Sem interpretador de presets lógicos MIDI do Cubase. |
| Scores | 12 | 0 | 0 | DEFER | Notação/diagramação não implementadas na DAW; sem importar fontes, símbolos ou código proprietário. |
| Score Align Elements | 7 | 0 | 0 | DEFER | Notação/diagramação não implementadas na DAW; sem importar fontes, símbolos ou código proprietário. |
| Score Symbol Palettes | 16 | 0 | 0 | DEFER | Notação/diagramação não implementadas na DAW; sem importar fontes, símbolos ou código proprietário. |
| Score Meter Scale | 20 | 0 | 0 | DEFER | Notação/diagramação não implementadas na DAW; sem importar fontes, símbolos ou código proprietário. |
| Workspaces | 12 | 0 | 12 | ADAPT | Docking, tabs, float, presets e persistência próprios; atalhos numerados de workspaces do XML não importados. |
| Windows | 5 | 0 | 0 | PRESERVE | Gerenciamento de janela nativa Tauri preservado; não replica múltiplas janelas Cubase. |
| Macro | 7 | 0 | 7 | REJECT | Macros do XML não são executadas. Sem shell ou execução arbitrária. |

## Fontes verificáveis

- `ycs-daw/overrides/src/cubase-key-import.ts`: adaptador XML e recusa de entidades/conflitos.
- `ycs-daw/overrides/src/command-registry.ts`: 67 ações YCS registradas; `KEY_COMMANDS_DEV8.md` informa teclas e contexto.
- `ycs-daw/overrides/src/commands-react.tsx`: foco, disponibilidade e proteção de campos de texto.
- `DawWorkspace.tsx`, `AudioArrangement.tsx`, `EventEditor.tsx`, `Workspace.tsx`, `ConsolePanel.tsx`: caminhos reais de interface.
- `scripts/verify-daw-workflow.mjs` e `scripts/verify-music-ui.mjs`: cenários de navegador. O IPC de teste não é evidência de áudio físico.
- `core/tests/workflow_recording.rs`, testes existentes do core e QA nativo: áudio, fonte original, undo/redo e persistência.
- `COMMAND_IMPORT_COVERAGE_DEV8.json`: contagens e correspondências de categoria, com SHA-256 da referência.

Os atalhos padrão da YCS foram conferidos separadamente no manual oficial Cubase Pro 15.0, listado em `WORKFLOW_DEV8.md`. O preset Pro Tools não foi usado como prova das teclas padrão do Cubase.
