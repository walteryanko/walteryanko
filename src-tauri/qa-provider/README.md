# Offline provider contract QA

This standalone host workspace includes the production `src-tauri/src/ai.rs` directly. No provider logic or test is copied. It compiles that module with the same dependency specifications used by the Windows application, without loading Tauri or an audio device.

From the repository root:

```bash
CARGO_TARGET_DIR="$PWD/target" cargo test --manifest-path src-tauri/qa-provider/Cargo.toml --offline
```

On Windows PowerShell, after restoring Cargo dependencies for the application:

```powershell
$env:CARGO_TARGET_DIR = Join-Path $PWD 'target'
cargo test --manifest-path src-tauri/qa-provider/Cargo.toml --offline
```

The two existing tests check that provider context excludes PCM, waveform and original filesystem paths, and that the structured plan schema closes both the top-level object and actions. They do not validate a live OpenAI response, credential storage or the application interface. No API key or network request is used.

Execution evidence: `docs/qa-v1-evidence/provider-contract-tests.txt`.
