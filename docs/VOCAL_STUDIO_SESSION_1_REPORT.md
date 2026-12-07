# StemPilot AI Studio 2.0.0-beta.10 — Vocal Studio

Entrega de 4 de outubro de 2026: build beta disponível, com Setup Windows x64 gerado e conteúdo conferido. A homologação de instalação, WASAPI/dispositivos e escuta em Windows real permanece pendente. O pacote não tem assinatura Authenticode.

## Resultado

| Verificação desta entrega | Resultado |
|---|---|
| Rust: core, app, separação e integrações explícitas | 218 PASS |
| Interface: layout/spectrum e DOM | 57 PASS |
| Vocal Studio no aplicativo Tauri release, Linux | 15/15 PASS |
| Regressão geral no aplicativo Tauri release, Linux | 23/23 PASS |
| Setup NSIS e aplicativo Windows x64 | Payload íntegro, versão correta |
| Modelo HTDemucs incluído | 83.994.361 bytes; SHA-256 confirmado |
| Instalação e áudio em Windows real | Não executados nesta sessão |

O Vocal Studio foi exercitado com análise de pitch, waveform/marker, cache, Cleanup/Pitch/Rider/De-ess, Preview/A-B/Apply/Undo/Redo, Tighten Stack, Width, contexto instrumental, Doctor Listen, cancelamento, exports de vocal/Vocal Bus/Mix e reabertura de projeto beta.9. Os áudios de QA são sinais sintéticos; não houve avaliação musical por escuta humana.

A regressão geral inclui mix/master, WAV conferido por FFmpeg, MP3, HTDemucs real pelo fluxo Full Auto e painel de separação, cancelamento, preservação de arquivos concluídos e recuperação após interrupção. O encerramento forçado pode deixar um staging não publicado; o teste verifica que WAVs concluídos ficam intactos e que o projeto reabre/exporta novamente. O áudio de QA usa sink virtual PulseAudio com relógio; não representa um dispositivo Windows físico.

## Finalização realizada

Fonte completa recuperada e checkpoint05 aplicado. Mantidos o sync do WAV finalizado e a retirada explícita do staging. Acrescentado teste de cancelamento após escrita de samples e durante verificação, em 44,1/48 kHz, preservando WAV, relatório e projeto anteriores. O gerador de fixture vocal agora grava frames completos, sincroniza e verifica cabeçalho/duração; o runner informa o método e caminho de falhas WebDriver. Nenhum DSP foi desativado para compilar Windows.

O disco sincronizado deste ambiente reapresentou um staging antigo após publicação. A execução completa em disco temporário local passou com o mesmo binário/código de exportação. Uma primeira execução local recebeu uma falha transitória WebDriver ao fechar/reabrir; a segunda execução completa passou 23/23. Estas observações são registradas, sem contabilizar tentativas falhas como PASS.

## Pacote para Windows

Arquivo: `StemPilot_AI_Studio_2.0.0-beta.10_Vocal_Studio_Setup.exe`

Tamanho: 81,797,141 bytes. Instalação NSIS por usuário. Inclui aplicativo AMD64/PE32+ GUI, modelo e licenças. O bootstrap WebView2 pode precisar de internet se esse runtime não estiver instalado. Node, Rust, Python e FFmpeg são ferramentas de desenvolvimento/QA; não são dependências exigidas pelo usuário do instalador.

SHA-256 do Setup:

`9000dca14a39fcca956940b5daa0e9648b66f9094b64279ca45c90914ae90134`

SHA-256 do aplicativo extraído:

`258aa5fc7b3f2027c02334a8f10e4c2731bb47feb97d1fef4e20b152ea80b0b8`

SHA-256 do modelo:

`72b17c42d308982ddb5069bc3bf48b81a5aac4cb6516e4366c0fa7cef6df0064`

As três entradas foram extraídas para fluxo de bytes e conferidas. O PE do instalador é idêntico ao aplicativo empacotado do build. ProductVersion/FileVersion são `2.0.0-beta.10`. Imports não exigem DLLs redistribuíveis MSVCP/VCRUNTIME. A configuração do bundle mantém PortuguêsBR/Inglês e WebView2 download bootstrap.

Toolchain: Rust 1.94.0, cargo-xwin 0.23.1, Clang/LLD 22.1.8 e NSIS 3.09. SDK fixado em windows-msvc-sysroot 2026-09-11, tar SHA-256 `c229d285c85fa7260372ffec18dceffcc1ba46faa8c166f80490044c388e4a34`; o próprio cargo-xwin preparou o cache. Compilação e bundle foram separados. Na segunda tentativa de bundle, Tauri avisou que o marcador NSIS já havia sido aplicado pela primeira; este app não implementa updater. A conferência posterior confirmou o PE final.

## Fonte e evidências

Código compilado: `05e59e4d8960edf29cfe59b3dda4312a8d11ec9e`. Revisão de QA: `8015720f2b83b7d21cc73fd2a6563dc6a9a8f09b`. A diferença entre essas revisões contém apenas scripts de QA; não altera arquivos de produção. A revisão final de documentação acompanha o ZIP da fonte em `SOURCE_SNAPSHOT.json`.

Recebimentos atuais estão em `docs/qa-beta10-final-evidence/`. `RELEASE_MANIFEST.json` na raiz descreve esta entrega. Os relatórios beta.9 e anteriores são históricos. Rebuild: `docs/REBUILD.md` e `scripts/build-windows-cross.sh`; validação Windows restante: `docs/WINDOWS_HARDWARE_VALIDATION_CHECKLIST.md`.

A edição Web existente foi preservada sem alterações nesta finalização Desktop. Não se declara RC estável, assinatura digital, performance em notebook Windows, soak prolongado ou certificação de qualidade musical.
