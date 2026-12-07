# QA Windows e critérios de publicação

Data: 2026-10-13. Base comprovada: 3822fa255bbadb3897658f174ddb61e6c9af1495 (dev.3). Implementação candidata: branch work/ycs-cubase-parity-20261013. Este documento distingue código de homologação.

## Resultado verificado: 1.0.0-dev.6

- Commit compilado: `dc7beabd44a0a33619500c9384da1c4037901fc6`.
- [Workflow 38429940133 — success](https://github.com/walteryanko/personal-composition-model/actions/runs/38429940133), job `115409495601`, concluído em 2026-10-13.
- Host: Microsoft Windows Server 2025; imagem `windows-2025-vs2026` versão `20260925.250.1`; Rust 1.94.0 x86_64-pc-windows-msvc.
- [Release de desenvolvimento](https://github.com/walteryanko/personal-composition-model/releases/tag/ycs-music-daw-1.0.0-dev.6), publicada às 16:55:03 UTC.

| Gate executado | Resultado |
|---|---|
| Python / Composer independente | 4 passaram |
| Node / comandos, gestos, layout e análise visual | 35 passaram; 0 falhas |
| Chromium / foco, presets e gestos de edição | PASS |
| Rust core + separation | 210 passaram; 0 falhas; 7 ignored |
| Sessão musical sintética e build Tauri/NSIS | PASS |
| E2E Portable e instalado | PASS em ambos |
| MIDI altera áudio; undo/redo exato; save/reopen | PASS |
| Exportar WAV, FLAC PCM24 e MP3 com verificação decodificada | PASS |
| Modelo incluído/hash; quatro stems por evento; undo/redo/reopen | PASS |
| Instalação em caminho Unicode/com espaços | PASS |
| Janela nativa, fechamento gracioso e desinstalação | PASS |
| Áudio físico, Lenovo e projetos pessoais | Pendente |

Os 7 testes opcionais ignorados não foram executados. O E2E neural obrigatório utilizou uma fixture sintética de 75 ms; valida integração, não qualidade musical. O pico WAV do E2E foi `0.169872716069221` linear em ambos os pacotes. A medição de separação está em STEM_SEPARATION_BENCHMARK.md.

### Artefatos publicados

| Arquivo | Bytes | SHA256 informado pelo GitHub após upload |
|---|---:|---|
| [SHA256SUMS.txt](https://github.com/walteryanko/personal-composition-model/releases/download/ycs-music-daw-1.0.0-dev.6/SHA256SUMS.txt) | 304 | `28bf7338738d0d48f8e794f6525a9f4017296ef8fc7301b4f03a6148d3229cfe` |
| [WINDOWS-BUILD-MANIFEST.json](https://github.com/walteryanko/personal-composition-model/releases/download/ycs-music-daw-1.0.0-dev.6/WINDOWS-BUILD-MANIFEST.json) | 1418 | `a5935c51c74fda0120a2719c3db622f1c3e38c2e1d811db7a0003d2e4d77d0de` |
| [YCS-Music-DAW-Portable-1.0.0-dev.6.zip](https://github.com/walteryanko/personal-composition-model/releases/download/ycs-music-daw-1.0.0-dev.6/YCS-Music-DAW-Portable-1.0.0-dev.6.zip) | 112758783 | `a6f7ead94e073e5c68b33a62069c0390d305d581c0232921808aa32ed2f96c01` |
| [YCS-Music-DAW-Setup-1.0.0-dev.6.exe](https://github.com/walteryanko/personal-composition-model/releases/download/ycs-music-daw-1.0.0-dev.6/YCS-Music-DAW-Setup-1.0.0-dev.6.exe) | 105521434 | `bf467133c7b67da4689866256ca528805c435d131e0726c0dc4b830bdace9270` |
| [YCS-Windows-Evidence-1.0.0-dev.6.zip](https://github.com/walteryanko/personal-composition-model/releases/download/ycs-music-daw-1.0.0-dev.6/YCS-Windows-Evidence-1.0.0-dev.6.zip) | 64950473 | `37d9ad20ba8e7daa7cff509db9dbe4d9b6b0d0c3fcd2150b5320079544d13c24` |

Todos os cinco ativos foram observados no estado `uploaded`. Os binários foram executados e verificados no runner Windows. O registro local usa o log concluído e os metadados dos ativos; não é uma segunda execução dos EXEs no ambiente Linux. O SHA256SUMS gerado pelo build cobre Setup, Portable e manifesto; o ZIP de evidências é criado depois, e seu digest está na tabela acima.

Evidência estruturada consultável: `evidence/windows-release-observation.json`. O ZIP contém os relatórios `portable-e2e.json`, `installed-e2e.json`, `windows-installer-smoke.json`, QA de navegador e log do build. Documentos posteriores ao build atualizam o estado sem alterar os binários publicados.

## Histórico da validação

Commit inicial de validação: 4ce1f5ded0d8618a5a247b51f7700f343e5e60ba.
Run inicial: https://github.com/walteryanko/personal-composition-model/actions/runs/38424934715

Os resultados finais devem ser lidos do workflow/manifesto da release correspondente; iniciar CI não equivale a aprovação.

Gates preservados: core/separation tests, sessão sintética real, runtime Python, codecs de fonte verificada, compilação Tauri/Windows, NSIS, E2E portable, E2E instalado, janela nativa, saída graciosa e desinstalação em caminho Unicode/com espaços. Gates novos: testes de teclado/gestos/patterns, modelo incluído/hash, inferência verdadeira por evento, mute/alinhamento/undo/redo/reopen.

Frontend local: TypeScript + Vite passaram. 35 testes Node e 4 testes Python passaram. Rust local encontrou bloqueio de acesso ao registro crates.io (HTTP 502), portanto não foi declarado como aprovado. REA encontrou incompatibilidade de ps, registrada separadamente. Teste browser possui harness isolado de produto; áudio não é simulado para alegar validação nativa.

Publicação somente após gates, como prerelease privada de desenvolvimento. Os artefatos incluem Setup, Portable, SHA256SUMS, build manifest e evidence ZIP. Se um gate falhar, corrigir a causa sem remover teste. Aprovação física de áudio/Lenovo/upgrade com projetos pessoais permanece pendente.

Conferência local em Chromium: Escape/pointercancel, Alt+drag, notas preservadas, foco de input/modal, teclas de ferramentas, bloqueio de pista, copiar/colar de áudio com identidade da fonte: PASS. Harness sem áudio; não substitui E2E nativo.

Regressões adicionais da dev.6: seleção do segundo evento ao trocar de pista mantém clip_id; selecionar MIDI não separa áudio de outra pista; Ctrl+Z durante drag cancela o gesto; apagar por botão direito no preset YCS pode ser cancelado; busca por tecla pressionada usa correspondência exata. Passaram no navegador local.

Run 38424934715 (primeira candidata) executou os testes de core/separation com sucesso, mas foi rejeitado na compilação Tauri: o helper de PoisonError foi usado para erros de IO/JSON e closures inferiram `str` no resultado. Correção: conversões explícitas e `Result<Value>` nas transações. Nenhum pacote desse run foi publicado. O gate não foi removido.

Contagem da primeira rodada (commit 4ce1f5d): 210 testes Rust passaram; 7 testes especializados marcados `ignored` não foram executados por esse comando. O teste neural dentro do E2E empacotado é um gate separado e não deve ser confundido com esses testes opcionais ou com um benchmark musical.
