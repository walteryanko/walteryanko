# YCS Music DAW × SoundCraft — auditoria REA

Data de execução: 2026-10-15. Candidato de desenvolvimento: 1.0.0-dev.7. Esta é uma auditoria seletiva de código, contratos e testes; não uma certificação de maturidade de todos os recursos dos dois produtos.

## Recuperação e proveniência

- Repositório YCS: `walteryanko/personal-composition-model`.
- Base efetiva: `work/ycs-cubase-parity-20261013`, commit `8af3558bb2d2c32561694ad83fe8485c51cc9224`, seis commits após `work/ycs-music-daw-20261013` (`3822fa255bbadb3897658f174ddb61e6c9af1495`). A release mais recente encontrada foi `ycs-music-daw-1.0.0-dev.6` (2026-10-13), posterior ao estado documental dev.3.
- Branch de integração: `work/ycs-soundcraft-integration-20261015`, derivada dessa base; a branch anterior foi preservada.
- Arquivo histórico `ycs-daw/source.zip`: SHA-256 `af9f2294433129625e72ed853ee9f1fe72d9d3a88f37c61dcf81327a1f93e9e7`. Os 42 overrides da base foram conferidos contra seus hashes e aplicados pelo recuperador existente. O arquivo histórico não foi substituído.
- SoundCraft: https://github.com/storytold/soundcraft, commit fixado `3a28a657692c1b98b28c276d8f61df9471074f0f`, workspace 0.7.0, licença `MIT OR Apache-2.0`. O branch remoto foi consultado em 2026-10-15; não se afirma que este commit era a revisão consultada pelo solicitante em 14/10.
- Origem do pequeno algoritmo adaptado: `crates/model/src/automation.rs`, `AutomationLane::value_at`. A opção MIT foi escolhida, com texto integral em `ycs-daw/overrides/docs/SOUNDCRAFT-NOTICE.txt`. O inventário e hashes constam de `docs/soundcraft-evidence/provenance.json`.

## Arquitetura YCS preservada

O projeto recuperável está em `ycs-daw/project` após `python ycs-daw/apply-overrides.py`. As alterações versionadas ficam em `ycs-daw/overrides`, com manifesto SHA-256. Não foi criada uma nova aplicação.

- `core/src/model.rs`: estado serializável `Project`/`Mix`/`Processing`; quatro buses históricos por função.
- `core/src/dsp.rs`: um único `Renderer`, utilizado por playback, medição e exportação. Inserts internos existentes (EQ, dinâmica, saturação, reverb), processamento vocal e master foram mantidos.
- `src-tauri/src/playback.rs`: worker de render e fila limitada de blocos; callback usa leitura não bloqueante. O novo compilador de grafo prepara vetores fora do processamento por amostra. Não há rede, IA ou novo mutex no console por amostra.
- `src-tauri/src/app.rs`: comandos IPC e transações; persistência, troca de renderer e logs. `core/src/project.rs` e snapshots em `core/src/model.rs`: salvamento e snapshots integrais de mix para undo/redo.
- `core/src/music.rs`, `src/PianoRoll.tsx`, `src/AudioArrangement.tsx`: MIDI, clips, fades, trim/slip, duplicação e edição manual já existem. Permanecem como fonte de verdade.
- `composer/worker.py` e integração musical preservados byte a byte; testes de determinismo, modelo não aprovado e modo independente continuam passando. Nenhum corpus/modelo/checkpoint pessoal foi recuperado para CI ou alterado; nenhum treinamento foi iniciado. Isso não comprova avaliação de qualidade dos modelos pessoais indisponíveis.
- `core/src/stem_studio.rs`, `separation/`, `src/StemStudioPanel.tsx`: separação e integração por evento preservadas. Processamento vocal e master existentes não foram substituídos por algoritmos SoundCraft. ACE-Step continua opcional/desativado no perfil existente.
- `encoded_export.rs` e build de codecs FLAC/MP3 preservados. O novo console chega a esses caminhos pelo mesmo renderer.
- React/Tauri mantidos. Não foram importados egui, marcas, assets ou outra camada de transporte/sessão.

## Inspeção dos 16 subsistemas SoundCraft

Os caminhos abaixo são relativos ao commit fixado. A presença de um teste na origem é evidência de implementação apenas na origem; a matriz distingue explicitamente integração YCS.

| Subsistema | Código/API e testes examinados | Achado, compatibilidade e risco |
|---|---|---|
| Mixer/roteamento | `crates/mix/src/lib.rs`: `MixEngine`, `sync`, `render`, `processing_order`; `model/src/mixer.rs`: `Mixer`, `Route`, `SendSlot`; testes `bus_aux_interval` | Modelo acoplado a Session/Track/hosts. Ordenação original usa heurística de profundidade limitada; não foi importada. Grafo YCS novo usa Kahn estável e rejeita ciclos, inclusive arestas de sends desativados. |
| DSP | `dsp/src/`, `dsp/tests/plugins.rs`, `offline_meters.rs`, `transients.rs`, `fuzz.rs` | Trait de plugins, EQ/dinâmica/efeitos/medidores com serde/rustfft. Nenhum DSP substituído: qualidade superior à cadeia YCS não demonstrada por audição ou benchmark comparativo. |
| Inserts | `model/src/mixer.rs::Insert`, `mix/src/lib.rs` | Estado e ordenação ligados ao registro de plugins; adoção de instâncias externas exige control-thread lifecycle. Preservar inserts internos YCS; não apresentar slots vazios como hosting. |
| Latência | `mix/src/lib.rs` cálculos track/aux/master; `mix/tests/master_insert_latency.rs` | Há compensação, mas a integração direta traria hosts/modelo completos. Novo grafo YCS só acrescenta operações de latência zero; não oferece PDC de plugins externos. Lookahead/master existente preservado. |
| Automação | `model/src/automation.rs`: `AutomationLane`, `value_at`, `write_range`, modos e testes | Interpolação linear na unidade do parâmetro, endpoints mantidos, passos para mute. Pequeno avaliador adaptado para segundos/f64 e validação estrita; Read/Bypass de dB/pan/send implementados. Modos de escrita ao vivo não importados. |
| Edição de áudio | `engine/src/cmd/edit.rs`, `edit_more.rs`, `clip.rs`, `clip_more.rs`; testes `edit_modes`, `trim_to_selection`, `consolidate_selection`, `random_edits` | Comandos operam sobre o modelo SoundCraft e histórico. YCS já possui operações essenciais não destrutivas. Shuffle/spot/comping/elastic avançados exigem semântica e regressões próprias; adiados. |
| MIDI | `midi/src/ops.rs`, `sequence.rs`, `smf.rs`; `engine/src/cmd/midi.rs`; teste `midi_offset` | Operações, sequências e SMF reutilizáveis conceitualmente; importação direta criaria um segundo modelo. Piano roll/quantização/export/composição existentes preservados. |
| Timebase | `time/src/tempo.rs::TempoMap`, `grid.rs`, conversões ticks/samples e testes | Mapas com eventos de tempo/métrica; YCS usa timeline musical e segundos. Tempo maps completos exigem migração de clips/automação; adiados. |
| Recording/monitoring | `playback/src/record.rs`, `devices.rs`, `lib.rs`; `engine/tests/recording.rs` | CPAL, buffers, captura e comandos; testes de engine não comprovam dispositivo físico. Preservadas correções Windows de gravação/sincronização da YCS. |
| CLAP/VST3 | `clap-host` e `vst3-host`: `scan.rs`, `plugin.rs`, `ffi.rs`; testes editor main thread/module exit; `engine/tests/clap_e2e.rs` | FFI inseguro isolado por crate, `libloading`, CLAP sys/VST3 bindings e janelas nativas. Carregamento in-process não comprova recuperação de crash. Hosting não integrado; exige scanner isolado e matriz Windows com plugins reais/estado/UI/licenças. |
| Instrumentos | `dsp/src` instrumentos e registro; `midi/src`; integração mix | Instrumentos internos e síntese não equivalem aos plugins YCS. Preservado caminho Composer DNA → MIDI editável → render de instrumentos YCS. |
| Sessão | `model/src/session.rs`, `engine/src/cmd/file.rs`, testes `session_transport`, `hostile_sessions` | Modelo próprio e validação; não importar gerenciador. Extensão opcional `mix.console` schema 1 na sessão YCS, com fallback neutro para arquivos antigos. |
| Undo/redo | `engine/src/` comandos/histórico, testes de edições aleatórias | Conceito preservado; console usa snapshot já existente da YCS. Aplicação atômica rejeita versão de console obsoleta antes da mudança. |
| Render/export | `mix::MixEngine`, `engine/src/cmd/file.rs`, testes `bounce`, `long_renders` | Caminhos offline compartilhados com mixer. YCS já usa renderer comum; novos buses/lanes nele garantem mesma avaliação por amostra. Exportações codificadas dependem codecs já aprovados. |
| Comandos/MCP | `crates/automation/src/`, testes de confinamento e controle | **soundcraft-automation é controle MCP, não o motor de curvas.** Testes cobrem raízes de leitura/escrita e recusa de caminhos externos. Não foi aberto servidor MCP/shell; novo comando local `console_update` é estruturado, validado, auditado e reversível. |
| CPU/memória | buffers e sincronização de `mix`, rayon condicionado ao alvo, testes DSP/render longo | Importar o workspace ampliaria dependências. Console próprio limita 128 canais configurados, 32 buses, 8 sends/canal, 4096 pontos/lane e 32768 pontos totais. Teste do renderer preparado mede zero alocações em 4800 frames com 32 buses aninhados; não inclui I/O por disco nem inicialização. |

## Integração efetiva P0

Novo `core/src/console.rs`: validação, avaliação de curvas, compilação de rotas e mistura. `Mix.console` é o estado persistido; o runtime é apenas sua representação compilada. Não há dois transportes nem dois estados editáveis concorrentes. Canais sem override seguem o bus por função já existente.

Fluxo: source → trim/fase → inserts existentes → automação antiga/width → tap pré-fader/pré-pan → fader e pan → tap pós-fader/pós-pan → saída/buses → master existente. Sends em faixa muted ou fora do solo também ficam silenciados. Buses suportam ganho, pan, mute, saída e sends. O controle pan de track existente continua no inspector; uma lane pan ativa assume o valor absoluto. Fader da lane é absoluto em dB, além do gain/trim existentes. Sends para `fx_bus` são somas de áudio; **não instanciam um reverb**. O reverb histórico permanece separado.

A interface `ConsolePanel.tsx` permite criar bus, editar rotas/sends/trim/fase/fader, pontos de volume/pan/send, Read/Bypass, aplicar e reverter rascunho. A aplicação inteira participa de um único undo. Não há gravação Write/Touch/Latch/Trim, seleção/movimento de múltiplos pontos, peak hold dedicado, VCA, mono selecionável ou inserts de plugin nos buses novos.

As curvas são avaliadas a cada amostra em segundos do transporte, linearmente em dB ou pan, evitando degraus por bloco. Não se promete ausência de clicks em mudanças manuais abruptas ou pontos intencionalmente extremos; a troca de renderer já usa o crossfade existente em playback.rs, mas a validação audível dessas transições e de clicks físicos continua pendente.

## Sessões e segurança

Arquivos antigos sem `console` usam default neutro; teste exige equivalência exata de amostras. Save/reopen e undo/redo mantêm console/rotas/lanes e hashes dos WAVs de origem. Schema desconhecido, destinos inválidos, ciclos, NaN, pontos duplicados/fora de ordem e limites excedidos são rejeitados antes de mutação. A nova versão lê versões anteriores; versões antigas da DAW podem rejeitar o campo novo. Mantenha backup antes de salvar uma sessão com dev.7; não há promessa de downgrade.

O comando `console_update` recebe `{console,expected}` e compara o estado esperado. Não aceita código, shell ou caminhos. Usa validação, histórico e logging já existentes. Não foi criado um agente autônomo nem ampliado acesso de filesystem/rede. Operações de render do console não chamam IA.

## Dependências, licenças e redistribuição

Mantidos Rust 1.94, Cargo.lock e dependências centrais YCS; alterada apenas a versão da aplicação no lockfile. SoundCraft foi testado com 1.94 nos crates selecionados; o requisito de UI mais novo não foi transferido. Não há dependências transitivas SoundCraft na aplicação entregue. O algoritmo adaptado usa apenas std e serde já presentes. Registros CLAP/VST3 e suas dependências foram examinados, mas não redistribuídos; por isso não se declara aprovação de SDKs/hosts completos. O notice MIT deve acompanhar instalador e portátil e é verificado no teste de instalação. Marca/wordmark/assets de SoundCraft excluídos. Codecs e HTDemucs mantêm os notices próprios anteriores.

## Evidência e limites

Baseline YCS: 196 testes core aprovados antes das mudanças, build frontend aprovado. Depois: 205 core +14 separation aprovados, zero falhas, sete testes neurais preexistentes ignorados por requererem modelo real; Composer Python 4/4; contratos UI 35/35; Chromium confirmou criação de bus/rota/send/ponto/aplicar/reverter e regressões anteriores. Esses testes de UI usam fixture explicitamente sem áudio; a prova de áudio está nos testes do core e no cenário nativo empacotado.

SoundCraft: 530 testes aprovados, zero falhas/ignorados nos pacotes `soundcraft-model`, `soundcraft-mix`, `soundcraft-dsp`, `soundcraft-midi`, `soundcraft-time`, `soundcraft-engine`, `soundcraft-automation`. Isso não comprova reprodução física, plugins comerciais nem UI egui. Log integral preservado. O teste CLAP da origem compila um plugin sintético de ganho e verifica processamento/estado; isso não valida plugins comerciais nem equivale a hosting na YCS. Uma tentativa inicial com o toolchain stable do ambiente falhou na geração de um arquivo de build; a execução completa fixada em 1.94, sem alterar código upstream e com debug info desativado no perfil de teste, concluiu com exit 0.

A build Windows conserva os gates anteriores e acrescenta duas importações, gain/pan/EQ, bus/send/automação, export WAV/FLAC/MP3, undo/redo, rejeição de estado obsoleto e reabertura exata no executável instalado e portátil. Resultado do workflow é registrado em `SOUNDCRAFT_RELEASE.md`; configuração do gate não equivale a execução. Validação física i5-7200U/8 GB, WASAPI/ASIO, microfone, audição de qualidade/dropouts e assinatura de código não foram realizadas neste Linux.

## Contrato local de integração

O comando Tauri existente recebe `op="console_update"` e `data={"console":<Console>,"expected":<Console anterior>}`. O caller lê `session.project.mix.console`, altera uma cópia, envia ambos e só considera sucesso após o retorno da sessão salva. Não é um endpoint de rede/MCP. A serialização pública está em `core/src/console.rs` e espelhada em `src/ConsolePanel.tsx`.

| Campo | Contrato efetivo |
|---|---|
| `schema` | Exatamente 1; versões desconhecidas são recusadas |
| `channels` | Mapa por ID de track existente, no máximo 128 overrides |
| `buses` | Mapa por ID `bus:...`, no máximo 32; nome não vazio até 120 bytes |
| `output` | Canal: null segue bus histórico por função; bus: destino obrigatório; destinos master, quatro buses históricos ou bus adicional existente |
| `trim_db` / `phase_invert` | Faixas: -60…24 dB, bool; antes dos inserts existentes |
| `fader_db` / bus `gain_db` | -120…12 dB; não substitui o gain de input legado |
| `sends` | Até oito, `target`, `level_db`, `pre_fader`, `enabled`; -120…12 dB |
| `read` / lane `enabled` | False usa parâmetros estáticos; não apaga curvas |
| `lanes[].parameter` | `fader_db`, `pan`, `send:N` com índice válido e sem duplicação |
| `points` | Tempo 0…1800 s, estritamente crescente; dB -120…12, pan -1…1; finitos; 4096/lane e 32768 totais |

As falhas são retornadas sem alterar a sessão. O comando não carrega DLL, não treina modelo e não recebe um caminho de arquivo. `undo`, `redo`, transporte e export continuam nos comandos existentes. Esse contrato prepara controle local verificável do mixer; não constitui interoperabilidade de plugins externos nem autorização irrestrita a agentes.

A inspeção de armazenamento global de Actions não estava exposta pelos endpoints permitidos do conector. A estratégia anterior de publicação em GitHub Releases foi mantida, sem apagar artefatos e sem adicionar uploads duplicados a Actions. A publicação da dev.7 foi confirmada pelo workflow 38679888324 e pela API de Releases: cinco assets publicados, sem falha de upload.

## Detalhes DSP e contratos para próximas integrações

`crates/dsp/src/lib.rs::Plugin` exige `prepare(sample_rate,max_block,channels)`, processamento planar in-place por blocos, `latency` em amostras, tail e eventos MIDI com offset. `save_state` pode alocar e a GUI tem contrato de thread principal. A YCS atual processa seu grafo interno por amostra; hospedar esse trait diretamente exigiria um adaptador de blocos, gestão de latência e ownership de estado. O comentário de contrato na origem não constitui prova de que qualquer plugin externo o respeita.

| Implementação SoundCraft | Evidência examinada | Decisão concreta |
|---|---|---|
| `plugins/eq.rs::Eq`, `biquad.rs` | Filtros de 1/7 bandas, setters e processamento; registry/params/resposta nos testes DSP | Preservar EQ YCS; adaptação futura só com testes de resposta e custo por sample-rate |
| `plugins/dynamics.rs::{Compressor,ExpanderGate,DeEsser,Maximizer}` | Envelope/dinâmica e processamento reais, não apenas registro | Não substituir a cadeia vocal/master atual; testes unitários não demonstram ganho de qualidade de voz |
| `plugins/harmonic.rs::Saturator` | Processamento não linear por amostra | Não assumir oversampling de saturação a partir da existência de true-peak 4× em outro módulo |
| `plugins/reverb.rs::Reverb`, `plugins/modulation.rs` | Efeito com buffers/estado, processamento e parâmetros | Adaptador de blocos e tails seria necessário; reverb e demais cadeias existentes permanecem |
| `meter.rs::{PeakMeter,RmsMeter,LoudnessMeter}` | Peak hold, RMS, LUFS e true peak; testes de 997 Hz, gating de silêncio e picos intersample | YCS já usa `core/src/loudness_meter.rs` com ebur128/medição compartilhada. Não duplicar medidor nem anunciar certificação |
| `plugins/utility.rs::Dither` | TPDF, requantização e noise shaping opcional | Preservar export_stream/master_export da YCS para não alterar silenciosamente os exports |
| `offline.rs`, `pitch_detect.rs` | Operações offline, formas de fade e análise; testes offline/transients | Candidatos P1, sem integração neste patch; elastic/pitch exige validação sonora antes de adoção |
| `midi/src/smf.rs` | Parser próprio, limites de 5 milhões de eventos/4096 tracks, PPQ 960; escrita SMF formato 1 | Esses limites/modelo não devem ser copiados cegamente para o perfil 8 GB. Preservar a implementação MIDI YCS e planejar conversão explícita antes de qualquer reúso |

O custo de um adaptador DSP/host é maior que o de extrair o avaliador matemático de curvas. A decisão de preservar os algoritmos atuais reduz risco de regressão audível; não afirma que os algoritmos de um projeto sejam universalmente superiores aos do outro.

A comparação remota entre o commit da release dev.6 `dc7beabd44a0a33619500c9384da1c4037901fc6` e a base recuperada `8af3558bb2d2c32561694ad83fe8485c51cc9224` contém somente 12 arquivos de documentação. O workflow histórico `38429940133` terminou com sucesso em 2026-10-13; seu log confirma portable/installed E2E, janela nativa e desinstalação. Trecho preservado em `soundcraft-evidence/windows-baseline-excerpt.log`. Isso é evidência histórica, não uma nova execução Windows do baseline neste patch.

O limite de sessão continua em 24 faixas, independentemente do limite defensivo de 128 entradas de Console. O histórico de snapshots foi preservado integralmente; sessões com curvas extensas e muitas versões ainda requerem medição de memória no hardware-alvo.
