# YCS Music DAW dev.8 — projeto, edição e mixagem

Data: 2026-10-16. Continuação da YCS existente, a partir de
`d17c9131ce8f79d62a8d78e4bd280a6e34486759` (aplicativo dev.7).
Não representa paridade completa com Cubase nem lançamento estável.

**Windows aprovado e publicado:** [instalador, portátil, hashes e resultado dos
testes](DELIVERY_DEV8.md). Run `38845235316`, código `1981f252cce47952de3437e685133093eb63a997`.
O relatório abaixo distingue a validação local anterior da verificação final Windows.

## Implementação entregue no código

| Fluxo | Implementação YCS | Evidência / limite |
|---|---|---|
| Projeto como tela principal | `DawWorkspace`, régua de compassos, lista fixa de pistas, eventos com formas de onda calculadas dos bins da fonte | Teste Playwright usa o `main.tsx` e o `App.tsx` de produção, com IPC de teste separado do áudio real |
| Seleção comum | Projeto, Inspector, strips e seletor do console usam a pista selecionada da App | Teste troca seleção nas duas direções e verifica identidade da pista |
| Zona inferior | Editor de áudio, piano roll e mixer como painéis/abas do Workspace existente; docking, float e redimensionamento preservados | Duplo clique/Ctrl+E mantém o projeto visível; presets antigos ganham editor fechado |
| Edição de eventos | Shift+clique para seleção na mesma pista, mover/nudge em grupo com limites comuns, duplicar, copiar/recortar/colar, colar na origem, quantizar início, split, gain, slip, fades, mute | Um commit por gesto; Escape/pointercancel restaura; fonte imutável. Transferência entre fontes/pistas e seleção de áudio multifaixa ainda não implementadas |
| Navegação | Busca de pista, grade selecionável, zoom total/seleção, seguir cursor, régua para seek, próximo/anterior evento, localizadores | Nudge segue grade; quantização de áudio move eventos, não faz warp/transient quantization |
| MIDI manual | Adicionar instrumento, importar/exportar MIDI, piano roll, quantização, transposição, instrumento interno, lock/freeze, edição numérica e lane de velocity | Síntese e edição existentes preservadas; não adiciona host VST/CLAP |
| Gravação | Take inserido na posição do cursor por `music::import_recording`, uma transação de undo, validação antes de publicar estado | Testes Rust conferem amostras, fase, silêncio anterior, undo/redo, save/reopen e hash da fonte. Captura CPAL física e compensação de latência pendentes |
| Atalhos | Preset Cubase compatível passa a ser padrão em novas instalações; preferências existentes preservadas | Ações dependem do contexto com foco. JSON YCS e XML Cubase suportados para comandos mapeados |
| XML de atalhos | Adaptador `cubase-key-import.ts`, listas de teclas e teclado numérico, contagem de ações sem equivalente, limite 512 kB, conflitos bloqueados | Não executa macros, não importa preferências arbitrárias, rejeita DTD/entidades. Nenhum arquivo Steinberg é distribuído |
| Composição fora da DAW | Compose, Generate, PatternComposer e controles PCM desconectados da App | Código/backend e dados das sessões permanecem para compatibilidade. O plugin Composer DNA ainda precisa ser construído; não se alega entrega do plugin |
| Perfil de 16 GB | Preset Visual equilibrado a 30 Hz, opção econômica a 8 Hz, hardware mostra RAM total/disponível | Workers CPU continuam limitados por RAM/núcleos e calibração existentes. Não amplia automaticamente limite de pistas ou memória, não requer GPU |
| Correções adicionais | Split limita fades ao novo trecho; App usa extensão dos eventos; persistência aceita Arranjo; intenção de play/pause independe da próxima leitura dos medidores | Testes de limites e App, verificação de persistência acrescentada ao QA nativo empacotado |

## Uso

1. Abra uma sessão existente ou importe áudio na tela **Projeto**.
2. Use **Layout de projeto** para aplicar Inspector à esquerda; layouts antigos são preservados por padrão.
3. Duplo clique no evento abre o editor inferior. **F3** mostra o mixer.
4. **Atalhos** permite escolher Cubase, YCS antigo ou Custom. O preset não promete ações ausentes.
5. Em **Settings → Visual**, escolha **Perfil 16 GB · edição fluida** e salve.
6. Em **Settings → Stems**, mantenha workers automáticos ou calibre no novo computador.
7. Para gravar, posicione o cursor, escolha uma entrada e use **Gravar take / Num \***. Finalize antes de editar. A posição é a âncora solicitada, sem promessa de sincronismo compensado com a saída física.

A composição inteligente deixa a interface. MIDI manual permanece editável; StemPilot,
Inspector, console, propostas de mixagem, mastering, WAV/FLAC/MP3 e dados antigos
permanecem. Nenhum corpus, checkpoint ou modelo pessoal foi treinado, removido ou
substituído. ACE-Step não foi ativado.

## REA do material Cubase

Inspeção estática efetivamente realizada: cabeçalhos PE x64, seções, bibliotecas
importadas, recursos de versão e presença de certificado; inventário OLE do MSI;
estrutura XML de comandos e categorias; metadados de ajuda. O executável informa
**15.0.5.114**. O preset analisado contém **43 categorias / 1.337 comandos** e é
**Pro Tools Key Commands**, não o preset padrão do Cubase. MSI: 217 streams OLE.
Hashes, tamanhos e inventário estão em `CUBASE15_STATIC_AUDIT.json`.

A comparação das 43 categorias com o adaptador efetivamente escrito está em
`FEATURE_COVERAGE_DEV8.md` e `COMMAND_IMPORT_COVERAGE_DEV8.json`. O preset completo
foi aceito pelo importador de produção em Chromium: 49 ações atribuídas,
131 comandos sem equivalente e 3 teclas não reconhecidas. Esses números medem
somente a importação de atalhos; não são porcentagem de paridade funcional.

O pacote do Drive provém de distribuição de terceiros; não houve validação
independente da assinatura Authenticode ou do hash oficial. Não foi executado
nenhum instalador, crack ou código do Cubase. A presença de certificado no PE não
comprova sua autenticidade. O PE importa `R2RTRUST.dll`, evidência adicional de
que este material não deve ser tratado como binário oficial autenticado. Não houve descompilação de algoritmos ou importação
de código/assets/fontes/skins proprietários. O adaptador XML e os comportamentos
são implementações próprias da YCS. Nenhum binário Cubase entra no repositório ou
nos pacotes YCS. A observação comportamental de Cubase licenciado em execução
continua pendente; esta é uma REA parcial, não uma auditoria integral concluída.

Contratos de atalhos/zonas conferidos no manual oficial Cubase Pro 15.0:

- https://www.steinberg.help/r/cubase-pro/15.0/en/cubase_nuendo/topics/key_commands/key_commands_edit_category_c.html
- https://www.steinberg.help/r/cubase-pro/15.0/en/cubase_nuendo/topics/key_commands/key_commands_transport_category_c.html
- https://www.steinberg.help/r/cubase-pro/15.0/en/cubase_nuendo/topics/key_commands/key_commands_tool_category_c.html
- https://www.steinberg.help/r/cubase-pro/15.0/en/cubase_nuendo/topics/key_commands/key_commands_window_zones_category_c.html
- https://www.steinberg.help/r/cubase-pro/15.0/en/cubase_nuendo/topics/key_commands/key_commands_zoom_category_c.html
- https://www.steinberg.help/r/cubase-pro/15.0/en/cubase_nuendo/topics/key_commands/key_commands_file_category_c.html
- https://www.steinberg.help/r/cubase-pro/15.0/en/cubase_nuendo/topics/key_commands/key_commands_nudge_category_c.html

## Validação local antes da build Windows

- Baseline: frontend compilado, 35 testes Node, 4 testes Python Composer,
  219 testes Rust/core/separation aprovados; 7 testes neurais ignorados pelo
  próprio baseline, preservados sem alterar suas condições.
- Patch: frontend compilado, 44 testes Node, 221 testes Rust aprovados; os mesmos
  7 ignorados. Python permanece intacto e é reexecutado pelo gate Windows.
- Playwright: regressões anteriores + App real com IPC de teste, 1600×1000 e
  1366×768 com área de eventos visível ao lado do editor inferior; edição, undo/redo, grupo, seleção, tabs, typing protection, velocity,
  perfil visual, transporte rápido, importador XML e detecção de erros JS.
- O teste de interface não prova áudio. Rust e QA nativo usam DSP/persistência
  reais; o áudio físico depende de hardware e continua pendente.
- Windows: pipeline conserva instalação, executável portátil/instalado,
  abertura de janela, exports, separação real, Composer legado, console,
  persistência e desinstalação. Resultado final deve ser consultado no run e
  no manifest da release; esta seção não antecipa aprovação.

## Comparação mensurada, sem alegação de aceleração

A sessão sintética CC0 `core/examples/ycs_session.rs`, CPU Linux deste ambiente,
48 kHz, quatro instrumentos, 30,3151667 s de render, foi executada no binário
baseline e no binário reconstruído após o patch. Execuções únicas, ambiente
compartilhado; tempos não são um benchmark estatístico do PC de 16 GB.

| Medida | Dev.7 | Dev.8 local |
|---|---:|---:|
| Síntese, segundos | 1,006617 | 1,105224 |
| Render DSP, segundos | 0,300521 | 0,349478 |
| JS principal Vite, kB antes de gzip | 539,38 | 548,02 |
| JS principal gzip, kB | 165,88 | 168,80 |
| CSS, kB antes de gzip | 139,31 | 146,98 |

WAV antes/depois com SHA-256 idêntico:
`c54e31d1bc5bf53cce14615f960ebcbacec12214996640e9f566a7d2fe673ae8`.
O render foi preservado. Não se alega redução de CPU, aumento de qualidade sonora
ou medição de RAM/startup físico. O callback de áudio e o DSP não foram alterados;
a nova importação de takes é trabalho de background antes de publicar estado.

## Adiados explicitamente

Paridade completa Cubase; seleção/clipboard de áudio entre fontes; comping;
time-stretch/warp; tempo maps; histórico de edição independente por editor;
control room; piano roll de 128 teclas e controladores MIDI completos; VST3/CLAP;
plugin Composer DNA; write/touch/latch de automação; eventos nomeáveis; macros
XML; ações destrutivas/time-range; atalhos de funções ainda sem implementação.
Os limites anteriores de 24 pistas e timeline de 30 minutos permanecem. A RAM de
16 GB amplia opções visuais/concorrência já controlada, não demonstra que esses
limites possam ser removidos com segurança.
