# Benchmark da integração SoundCraft P0

## Método e ambiente

Execução real em Linux x86_64, CPU exposta AMD EPYC 9V74, aproximadamente 9,7 GiB de RAM disponível no ambiente, Rust 1.94.0, profile release existente (`lto=false`, codegen-units=1). Não é o i5-7200U/8 GB nem Windows. O host é compartilhado, sem afinidade/controle térmico; compilações de auditoria ocorreram no mesmo ambiente. Portanto estes números são observações de custo e não justificam alegação de melhoria percentual.

Harness versionado: `ycs-daw/overrides/core/src/bin/console_benchmark.rs`. Cada caso cria 2/16/32 fontes estéreo senoidais sintéticas residentes de 2 s/48 kHz, amplitude 0,01, executa cinco construções e cinco renders de 96000 frames, consome a saída com black_box e checksum. Não mede decoder, disco, GUI ou latência de dispositivo. O baseline foi executado antes da alteração do renderer, com o mesmo gerador, loop e profile. A opção `--active` foi acrescentada depois; somente esse ramo depende do novo modelo console. JSONs contêm todas as amostras e tempos de construção.

Reproduzir estado novo: recuperar fonte/overrides, executar `cargo run --locked --release -p stempilot-core --bin console_benchmark`, depois o mesmo comando com `-- --active`. Para baseline, recuperar o commit YCS base indicado na auditoria e usar o harness sem o ramo `if active` (a geração de fontes e o loop de medição são idênticos). Não comparar execução debug com release.

## Tempos observados (mediana, milissegundos por 2 segundos de áudio)

| Tracks | Antes, renderer legado | Depois, console vazio | Depois, console ativo |
|---:|---:|---:|---:|
| 2 | 11,925 | 10,260 | 25,448 |
| 16 | 40,210 | 50,660 | 127,469 |
| 32 | 95,381 | 103,638 | 227,918 |

Ativo: todas as faixas para um bus adicional a -3 dB; send pré-fader para fx_bus a -18 dB e curva de fader -12→0 dB em 2 s por faixa. A cadeia é diferente da coluna neutra, portanto a diferença é custo de funcionalidade, não regressão sonora equivalente. O custo do console ativo é relevante e deve ser medido no hardware-alvo antes de promoção estável. O caminho vazio preserva o renderer legado; a variabilidade e as diferenças medidas não permitem afirmar ganho de CPU.

Arquivos: `soundcraft-evidence/baseline-benchmark.json`, `after-benchmark.json`, `active-benchmark.json`. O checksum dos três casos neutros coincide antes/depois, mas é apenas verificação auxiliar: a prova de igualdade é o null test por amostra.

## Integridade e trabalho em tempo real

- `core/tests/console.rs::neutral_console_nulls_against_legacy_with_room_pan_bus_and_dynamics`: igualdade exata dos vetores renderizados com console neutro, incluindo reverb/ganho de bus/pan/dinâmica.
- Testes de ganho analítico/fase, sends pré/pós, mute/solo, soma encadeada, pan/send/bus automation, seek, continuidade de curvas e chunking do renderer.
- `core/tests/console_realtime.rs`: alocador instrumentado no thread do teste, depois de preparar renderer/fontes residentes. Zero alocações/reallocações em 4800 frames com 32 buses encadeados e curva. Não mede alocações de construção, metering fora do loop ou I/O de fontes em disco.
- Dois WAVs importados, EQ, console, export, undo/redo, save/reopen e hashes originais em teste de integração. Fontes sintéticas próprias, sem gravações privadas.
- Playback/offline compartilham `Renderer`; a verificação não equivale a reprodução audível em dispositivo físico.

## Métricas ainda não validadas

CPU percentual do processo, RAM de sessão real, startup frio, tempo de abertura de projetos grandes, latência roundtrip, dropouts sob carga, baixa memória física e horas de estabilidade: pendentes. Limites de grafo/pontos e testes de filas existentes reduzem risco, mas não substituem ensaio no perfil YCS_LOW_RESOURCE_8GB. Não há benchmark de qualidade comparando EQ/reverb neurais ou plugins externos; nenhum desses algoritmos foi trocado.

O workflow Windows executa o pacote real e registra exportações e integridade. Instalação/execução nativa não são benchmark de hardware nem validação de ASIO/WASAPI físico. Consulte `SOUNDCRAFT_RELEASE.md` para o resultado efetivamente observado.

## Repetição pareada após encerrar as compilações locais

Para investigar a variabilidade observada, a base dev.6 foi recuperada novamente em diretório separado, com os mesmos 42 overrides e hash do arquivo. Compilaram-se dois executáveis release com Rust 1.94: base e integração. Foram executadas três rodadas sequenciais na ordem antes → depois neutro → depois ativo, sem compilações concorrentes deste trabalho. Cada execução contém cinco renders por tamanho: 15 observações por célula. Não há controle de outros usuários do host.

| Tracks | Antes (ms) | Depois neutro (ms) | Depois ativo (ms) |
|---:|---:|---:|---:|
| 2 | 8,670 | 9,811 | 23,389 |
| 16 | 40,436 | 44,108 | 106,912 |
| 32 | 93,017 | 91,435 | 208,575 |

CPU total por invocação completa (15 renders mais criação das fontes), mediana de user+system: antes 0,776 s; depois neutro 0,813 s; depois ativo 1,835 s. Max RSS observado: antes 25668–25724 KiB; depois neutro 25852–25856 KiB; ativo 25708–25776 KiB. Esses valores pertencem ao harness residente, não à aplicação Tauri, sessão completa ou modelo neural. Não medem memória em baixa disponibilidade.

Dados completos e hashes dos executáveis: `soundcraft-evidence/paired-benchmark.json`. Coletor com `wait4`: `paired-runner.py`; gerador baseline exato: `baseline-benchmark-harness.rs`. O código de processamento de áudio do commit da build Windows é o mesmo medido; a correção posterior de rascunho React não altera o renderer.

O ensaio confirma custo adicional substancial com curvas/sends ativos e não uma melhoria geral de CPU. Otimização por segmentos ou vetorização fica para revisão posterior com teste de equivalência; não se sacrificou determinismo para melhorar um número deste ambiente.

O carregador de sessões YCS mantém seu limite anterior de **24 faixas** (`project::validate`). O caso de 32 fontes é um stress test do renderer isolado; não significa suporte a sessões de 32/128 tracks na interface. O limite defensivo de 128 entradas no Console não aumenta o limite de Project. O histórico existente usa snapshots completos; muitos pontos e muitas versões aumentam memória e tamanho de sessão. Não houve poda de histórico nem descarte de undo para obter resultados menores, e sessões longas com muitas curvas precisam de ensaio de memória específico.
