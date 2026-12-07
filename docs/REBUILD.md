# Rebuild — Windows 2.0.0-beta.10

## Windows nativo

Pré-requisitos de desenvolvimento: Node.js 22+, npm, Rust 1.94.0 MSVC x64, Visual Studio Build Tools com Desktop development with C++, Windows SDK e WebView2. Não são requisitos do usuário final.

```powershell
powershell -ExecutionPolicy Bypass -File scripts/build-windows.ps1
```

O script deriva a versão de `tauri.conf.json` e valida igualdade com `package.json` e o pacote Rust do aplicativo antes de criar nomes de artefato. Confere SHA-256 do modelo, instala dependências pelo lockfile, executa testes e produz NSIS/MSI em `release`. MSI só é anunciado quando efetivamente gerado.

```powershell
$env:STEMPILOT_MODEL = (Resolve-Path models/ggml-model-htdemucs-4s-f16.bin).Path
cargo test --locked --release -p stempilot-separation --test integration -- --ignored --test-threads=1
cargo run --release -p stempilot-core --bin qa -- qa-output
./scripts/windows-smoke.ps1
```

O smoke instala, confere versão/modelo, executa self-test via CLI, abre janela, fecha e desinstala. Não substitui o roteiro de áudio interativo do WINDOWS_QA.md.

`.github/workflows/windows.yml` configura `windows-latest`, acionado manualmente ou por tag. Não foi executado nesta sessão: não havia repositório privado StemPilot conectado ou ferramenta para criar/disparar um runner novo.

## Cross-build Windows

Host Linux x86_64; Rust 1.94.0, cargo-xwin 0.23.1 com backend `clang`, target MSVC x64, Clang/LLD **22.1.8** e NSIS **3.09**. A recuperação do toolchain e seus recibos nesta sessão estão descritos em `WINDOWS_QA.md`. A validação específica beta.8 está em COLOR_TURBO_REPORT.md. As verificações detalhadas de sysroot citadas abaixo são recibos históricos, não uma nova auditoria de cada arquivo nesta rodada. Os recibos históricos da versão 1.1.0 permanecem em `qa-1.1.0-evidence/`.

Sysroot: [windows-msvc-sysroot, release 2026-09-11](https://github.com/trcrsired/windows-msvc-sysroot/releases/tag/2026-09-11), distribuído pelo upstream usado pelo backend clang do cargo-xwin. Arquivo de 282.134.396 bytes; SHA-256 `c229d285c85fa7260372ffec18dceffcc1ba46faa8c166f80490044c388e4a34`. A conferência incluiu os 9.519 arquivos extraídos e presença da licença Microsoft. Esse snapshot usa a pasta `include/c++/msvcstl` e requer Clang 22; não desative a verificação de compatibilidade da STL.

Com `clang` e `lld-link` 22.1.8 disponíveis no PATH, configure um cache dedicado (substitua o caminho de exemplo):

```bash
chmod +x scripts/cross-clang/clang
export STEMPILOT_REAL_CLANG=/usr/lib/llvm-22/bin/clang
export PATH="$PWD/scripts/cross-clang:/usr/lib/llvm-22/bin:$PATH"
export XWIN_CROSS_COMPILER=clang
export XWIN_CACHE_DIR=/caminho/cache-windows
export XWIN_MSVC_SYSROOT_DOWNLOAD_URL=https://github.com/trcrsired/windows-msvc-sysroot/releases/download/2026-09-11/windows-msvc-sysroot.tar.xz
cargo xwin cache windows-msvc-sysroot
export CXXFLAGS="-nostdinc -I$XWIN_CACHE_DIR/windows-msvc-sysroot/windows-msvc-sysroot/include/c++/msvcstl"
```

O wrapper portátil em `scripts/cross-clang/clang` prioriza os intrínsecos oficiais do Clang antes das declarações do sysroot. Ele não altera o código DSP nem desativa SIMD. Os comandos completos e requisitos estão em `scripts/cross-clang/README.md`.

O caminho padrão, sem `XWIN_CACHE_DIR`, é `$HOME/.cache/cargo-xwin/windows-msvc-sysroot/windows-msvc-sysroot`. Execute apenas uma preparação do sysroot por cache. Na sessão 2.0, o cliente HTTP interno do cargo-xwin falhou; o arquivo oficial previamente obtido e verificado foi fornecido por cache HTTP local temporário. O próprio cargo-xwin extraiu e criou seu marcador normal; 9.519 arquivos foram depois comparados com o tar original. Não fabricar marcadores de cache.


```bash
npm ci
npm run build
node --test scripts/test-workspace-layout.mjs scripts/test-visual-mix.mjs scripts/test-spectrum.mjs
cargo test --locked --release -p stempilot-core -p stempilot-separation
XWIN_ARCH=x86_64 cargo xwin build --locked --release --target x86_64-pc-windows-msvc -p stempilot-ai-studio
npm run tauri -- bundle --target x86_64-pc-windows-msvc --bundles nsis
```

Compilação e empacotamento são separados para evitar flags de runtime conflitantes de `tauri build` cross com cargo-xwin. O resultado é PE Windows x64, não executável Linux renomeado. O NSIS inclui app, modelo, licenças (incluindo as dependências novas de loudness) e tratamento do bootstrapper WebView2. Não recebeu assinatura Authenticode.

## Testes sem hardware

```bash
cargo test --locked --offline -p stempilot-core -p stempilot-separation
node --test scripts/test-workspace-layout.mjs scripts/test-visual-mix.mjs scripts/test-spectrum.mjs
CARGO_TARGET_DIR="$PWD/target" cargo test --locked --offline --manifest-path src-tauri/src/app/separation/qa-harness/Cargo.toml
CARGO_TARGET_DIR="$PWD/target" cargo test --locked --offline --manifest-path src-tauri/qa-provider/Cargo.toml
```

O harness de original-master inclui o módulo real de persistência/A-B. O harness de provider inclui o adapter real para testar contexto/schema sem chamadas pagas. Não simulam driver, instalação ou inferência neural. Os testes neurais exigem a execução explícita indicada acima.

As fontes incluem lockfiles, assets YCS, Eigen/demucs.cpp e o modelo fixado. Excluem target, node_modules, SDKs, projetos pessoais e chaves. Rebuild pode gerar hash diferente devido ao toolchain/empacotador; a evidência entregue corresponde ao binário distribuído.

## Regressão MP3 1.0.2

O workspace e os dois harnesses apontam para `vendor/symphonia-bundle-mp3` por `[patch.crates-io]`. Preserve a pasta no rebuild; o pacote original 0.5.5 reproduz o defeito. A modificação e a licença estão nessa pasta.

```bash
cargo test --locked --release --offline -p stempilot-core --test mp3_boundary
# Opcional: exporta PCM de um arquivo local para comparação independente.
# O destino precisa ser um arquivo novo; nunca use o caminho do original.
cargo run --release --offline -p stempilot-core --example verify_mp3 -- /caminho/entrada.mp3 /caminho/novo-pcm.f32
```

Os quatro testes de regressão usam apenas silêncio MPEG construído por `scripts/generate-mp3-boundary-fixtures.py`. Os dois testes `supplied_mp3` do harness original-master são ignorados por padrão e exigem `STEMPILOT_QA_MP3` apontando especificamente para o arquivo local que reproduziu esta falha; conferem o SHA-256 conhecido. Esse arquivo não é distribuído. Execute-os explicitamente com `-- --include-ignored --test-threads=1` somente quando tiver a entrada correspondente.

FFmpeg foi usado como referência independente durante QA; não é uma dependência do aplicativo nem do instalador.

## Verificação da interface 2.0

O harness separado em `qa-ui/README.md` testa os componentes reais com dados sintéticos, sem driver de áudio. Não entra no build de produção. Inclui preparação para viewports de notebook e testes de interações DOM. Esse harness não substitui a homologação Windows. Consulte o status visual efetivamente realizado no relatório da sessão, sem inferi-lo a partir de testes DOM.

```bash
# Instale jsdom@26.1.0 fora das dependências de produção e indique seu node_modules:
STEMPILOT_QA_NODE_MODULES=/caminho/qa/node_modules node --test qa-ui/test-workspace-dom.mjs qa-ui/test-master-dom.mjs qa-ui/test-fullauto-dom.mjs
```

## Medidor EBU compartilhado / WASM

O desktop usa o módulo Rust diretamente. A edição Web usa o mesmo medidor compilado para WASM; não faz upload de áudio para medir loudness. Fonte, lockfile e instruções em `tools/loudness-wasm/README.md`.

```bash
rustup target add wasm32-unknown-unknown --toolchain 1.94.0
cargo build --locked --release --target wasm32-unknown-unknown --manifest-path tools/loudness-wasm/Cargo.toml
cargo build --locked --release -p stempilot-core --example measure_loudness
node tools/loudness-wasm/test-meter.mjs tools/loudness-wasm/target/wasm32-unknown-unknown/release/stempilot_loudness_wasm.wasm target/release/examples/measure_loudness
```

Em Windows, o último argumento do teste aponta para `measure_loudness.exe`. Preserve os avisos de licença em `docs/LOUDNESS_LICENSES.txt` e no recurso `THIRD_PARTY_LICENSES.txt`.

O guia original da 1.1.0 permanece em `releases/1.1.0/REBUILD.md`; os guias anteriores e a correção MP3 continuam preservados.

## Session 2

Executar também `python3 scripts/validate-export-matrix.py <pasta-da-matriz>`. O novo exemplo `beta_qa` aceita `<pasta> exports` ou `<pasta> <4|8|16|24> <180|360|600>`. Consulte AUDIO_PERFORMANCE.md.

Em instalação relocada de NSIS, Tauri remove `NSISDIR` do ambiente antes de executar o compilador. Use um launcher chamado `makensis`, antes do binário real no PATH, que exporte o diretório `share/nsis` correto e execute o compilador por caminho absoluto. Definir apenas a variável no shell pai não basta. A primeira tentativa desta sessão falhou nessa localização; o launcher corrigiu o empacotamento. A segunda tentativa avisou que o marcador do bundle já havia sido alterado pela primeira; não há plugin updater implementado. O PE final foi extraído e comparado byte a byte com o build.

O modelo completo foi descompactado do instalador para stdout e conferido por tamanho/SHA-256. Duas extrações diretas ao filesystem temporário deste ambiente truncaram o arquivo apesar de exit 0; o fluxo de bytes integral confirmou que o pacote contém todos os 83.994.361 bytes. Consulte `qa-session2-evidence/WINDOWS_BUILD_ARTIFACT.json`. Esse teste não substitui a instalação em Windows.

## Capacity beta.3

Historical capacity beta.3: package manifests at that checkpoint were 2.0.0-beta.3. The preceding beta.2 build receipts are historical. Preserve all versions in package.json, package-lock.json, the three workspace Cargo manifests/lockfile, frontend version label and Tauri config.

The capacity regression command is `cargo test --locked --release -p stempilot-core --test capacity`. Real-file acceptance: `cargo run --locked --release -p stempilot-core --example capacity_qa -- /new/qa/8x12 8 720`, then `/new/qa/12x8 12 480`. See CAPACITY_96_MINUTES_QA.md.

Do not regenerate dependency versions to bump package metadata. The release preserves the beta.2 dependency resolutions.

## Master Patch beta.7

Historical beta.7 checkpoint. Read `qa-e2e/README.md` for the real native WebDriver suite and `ENGINE_BETA7.md` for PCM cache/recovery. Source checkpoint: branch `pre-master-patch-rc1`; patch branch `hardening-96min-beta7`. No Windows hardware certification is implied by the cross build. The release report contains final measured evidence. Clang/LLD 22 also needs `llvm-lib` on PATH; the build here used the available official LLVM 18 archive tool.

## Correção beta.9

Mesmos toolchains e dependências bloqueadas. Confirme o bit executável de `scripts/cross-clang/clang` no mesmo shell do build e valide que `command -v clang` resolve para esse wrapper. Sem isso, os headers MSVC podem produzir erros de assembly e símbolos SIMD indefinidos; não desative SIMD para contornar o erro. O processo de QA deve incluir `qa-ui/test-fullauto-dom.mjs`, testes `hardware`, `runtime_tests` e `app::performance::tests`, e o fluxo Full Auto com arquivo real pelo seletor. A fonte foi recuperada do ZIP beta.8 verificado; o novo checkpoint local não substitui o histórico original de commits dessa release.

## Entrega beta.10 de 2026-10-04

Consulte VOCAL_STUDIO_SESSION_1_REPORT.md e qa-beta10-final-evidence/ para o build efetivamente distribuído. Mantidos os toolchains/SDK fixados acima. Execute o gerador vocal atual, que sincroniza e verifica o WAV antes do teste. Em ambiente com espelhamento assíncrono de arquivos, execute os projetos de QA em disco temporário local e preserve resultados/logs/screenshots após a execução; não apague staging para fabricar um PASS. O teste geral final passou 23/23 com os asserts de staging/cancelamento intactos. A execução nativa Windows permanece pendente.
