# Matriz de integração SoundCraft

Base e commits: [auditoria](SOUNDCRAFT_REA_AUDIT.md). Estado refere-se a código e testes efetivos, não ao README da origem. P0 deste patch é uma entrega parcial e deliberadamente limitada.

| Recurso | Origem inspecionada | Estado YCS anterior | Decisão | Resultado/evidência e custo/risco |
|---|---|---|---|---|---|
| Mixer/trim/fase/fader | model/mixer, mix | gain/pan/mute/solo/inserts internos | ADAPT | Novos trim/fase/fader no renderer; testes analíticos e null test. Risco de alterar gain staging coberto por default neutro. |
| Buses/groups/aux | mix processing_order | 4 buses fixos | REIMPLEMENT | Até 32 buses adicionais, saída encadeada e soma. Kahn independente, rejeição de ciclos. Teste grafo profundo e métricas. |
| Sends pré/pós | model SendSlot, mix | send reverb histórico | ADAPT | 8 sends por canal/bus, taps documentados; testes mute/solo/níveis. Não cria efeito automaticamente. |
| Pan/medidores | mix, dsp | pan stereo e peaks | PRESERVE/ADAPT | Pan existente preservado; bus pan e peaks acrescentados. Peak hold e seleção mono adiados. |
| VCA/sidechain livre | mix/model | duck/sidechain interno | DEFER | Sem novo VCA ou grafo sidechain; exige semântica e PDC. |
| PDC plugins | mix latency | lookahead master existente | DEFER | Novos caminhos são zero-latency; não se alega compensação externa. Regressão de alinhamento coberta pelo null test. |
| Read/Bypass curvas | model AutomationLane | automação por ações/seções | ADAPT | Avaliador atribuído MIT; lanes dB/pan/send por amostra, timeline, persistência e undo; 8 testes funcionais +1 alocação. |
| Write/Touch/Latch/Trim | model AutomationMode, engine | ausentes no editor contínuo | DEFER | Precisa captura de gestos, retorno ao Read e tratamento de transporte; UI não anuncia como disponível. |
| Editor de pontos | model automation | sem editor contínuo dessas lanes | REIMPLEMENT | React/SVG + edição por tempo/valor, selecionar, adicionar/remover; browser testa payload/aplicar/reverter. Multi-seleção/drag de curvas adiado. |
| EQ/dynamics/de-esser/saturação/reverb | dsp plugins | cadeias internas/vocal/master | PRESERVE | Nenhum algoritmo substituído; qualidade superior SoundCraft não demonstrada. |
| True peak/loudness/dither/oversampling | dsp meters/utility | medição/master próprios | PRESERVE/DEFER | Mantidas implementações YCS. Comparação psicoacústica e CPU necessária antes de trocar. |
| Slip/grid/split/trim/gain/fades/duplicate | engine cmd clip/edit | já implementados | PRESERVE | Gestos anteriores e regressões mantidos. Não importar interface egui. |
| Shuffle/spot/smart tool/comping/consolidate avançado | engine cmd edit_more/clip_more | cobertura parcial | DEFER | Nova semântica de regiões/takes exigiria migração e testes de fonte. Elastic Audio sem qualidade comprovada não integrado. |
| Piano roll/notas/velocity/quantização/transposição | midi ops/sequence | existentes | PRESERVE | Composer DNA e edição manual preservados; testes core/music + Composer. |
| Tempo maps/step input/multifaixa avançada | time TempoMap/grid, midi | limitados | DEFER | Adaptar tempos exige migrar MIDI/clips/automação juntos. Não criar segundo timebase. |
| MusicXML/partitura | modelo/engine | não comprovados | DEFER | Sem implementação nova; ausência de teste compatível impede promoção. |
| Hosting VST3/CLAP | host scan/plugin/ffi | não funcional como host profissional | DEFER | Custo alto: isolamento crash, scanning, estado, UI, automação, latência e testes plugins Windows. Nenhum scanner apresentado como host pronto. |
| MixForge/MasterForge/VoxCraft/Composer DNA VST | contratos internos/hosts | cadeia e inteligência próprias | PRESERVE/DEFER | Nenhum dos quatro plugins foi refeito. Hosting real/interoperabilidade externa ainda pendente; não há interface fictícia anunciada. |
| Sessão/undo/redo | model session/engine | estáveis na base | PRESERVE | Extensão opcional schema 1 e snapshots existentes; roundtrip/hash/undo/redo aprovados. |
| Export WAV/FLAC/MP3 | mix/file | existentes dev.6 | PRESERVE | Console participa renderer comum; WAV teste core; WAV/FLAC/MP3 aprovados no executável portátil e instalado Windows, run 38679888324. |
| Recording/monitoring | playback record/devices | correções Windows anteriores | PRESERVE | Nenhuma troca backend; testes físicos pendentes. |
| Comando local console | automation MCP/engine | IPC estruturado existente | ADAPT | `console_update`, validação, estado esperado, log/undo. Não adiciona shell ou rede. |
| MCP/controle externo geral | automation | não exposto neste patch | DEFER | Só após consolidação dos comandos/escopos/confirmadores. Não é requisito para áudio local. |
| Importação da aplicação/egui | ui-egui/workspace | React/Tauri próprio | REJECT | Duplicaria sessão/motor e quebraria identidade. |
| CPU/memória | mix buffers/rayon | worker/fila limitada | ADAPT | Vetores pré-compilados, limites de recursos, zero alocações em teste preparado. Benchmark mostra custo, não ganho universal. |
