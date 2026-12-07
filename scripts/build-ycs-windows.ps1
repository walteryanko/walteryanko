$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
if (-not [Environment]::Is64BitProcess) { throw 'Build requires x64 Windows' }
$Version = (Get-Content src-tauri/tauri.conf.json -Raw | ConvertFrom-Json).version
New-Item qa-output -ItemType Directory -Force | Out-Null
Start-Transcript -Path qa-output/windows-build.log -Force | Out-Null
try {
  if (!(Test-Path 'docs/ycs-cubase-parity/USER_GUIDE.md') -or !(Test-Path 'docs/soundcraft-integration/SOUNDCRAFT_RELEASE.md')) { throw 'Release documentation is missing' }
  python scripts/prepare-separation-model.py
  if ($LASTEXITCODE) { throw 'Separation model verification failed' }
  python scripts/prepare-python.py
  if ($LASTEXITCODE) { throw 'Python runtime preparation failed' }
  python scripts/test-ycs-composer.py
  if ($LASTEXITCODE) { throw 'Composer tests failed' }
  npm ci --no-audit --no-fund
  if ($LASTEXITCODE) { throw 'npm ci failed' }
  node --test scripts/test-music-ux.mjs scripts/test-workspace-layout.mjs scripts/test-visual-mix.mjs scripts/test-spectrum.mjs scripts/test-daw-workflow.mjs
  if ($LASTEXITCODE) { throw 'UX contract tests failed' }
  node node_modules/playwright/cli.js install chromium
  if ($LASTEXITCODE) { throw 'Browser test runtime installation failed' }
  node scripts/run-music-ui.mjs
  if ($LASTEXITCODE) { throw 'Keyboard/mouse browser regression failed' }
  cargo test --locked --release -p stempilot-core -p stempilot-separation
  if ($LASTEXITCODE) { throw 'DSP tests failed' }
  cargo run --locked --release -p stempilot-core --example ycs_session -- qa-output/music
  if ($LASTEXITCODE) { throw 'Musical session failed' }
  npm run tauri -- build --bundles nsis
  if ($LASTEXITCODE) { throw 'Native Windows build failed' }
  New-Item release -ItemType Directory -Force | Out-Null
  $Setups = @(Get-ChildItem target/release/bundle/nsis -Filter '*setup.exe' -File)
  if ($Setups.Count -ne 1) { throw 'Expected exactly one NSIS installer' }
  $Setup = Join-Path $PWD "release/YCS-Music-DAW-Setup-$Version.exe"
  Copy-Item -LiteralPath $Setups[0].FullName -Destination $Setup
  $App = (Resolve-Path target/release/stempilot-ai-studio.exe).Path
  $Portable = Join-Path $PWD 'release/Portable'
  New-Item $Portable -ItemType Directory -Force | Out-Null
  Copy-Item -LiteralPath $App -Destination (Join-Path $Portable 'YCS Music DAW.exe')
  Copy-Item models (Join-Path $Portable 'models') -Recurse
  Copy-Item composer (Join-Path $Portable 'composer') -Recurse
  New-Item (Join-Path $Portable 'docs') -ItemType Directory -Force | Out-Null
  Copy-Item docs/ycs-cubase-parity (Join-Path $Portable 'docs/ycs-cubase-parity') -Recurse
  New-Item (Join-Path $Portable 'runtime') -ItemType Directory -Force | Out-Null
  Copy-Item runtime/python (Join-Path $Portable 'runtime/python') -Recurse
  Copy-Item runtime/ffmpeg (Join-Path $Portable 'runtime/ffmpeg') -Recurse
  New-Item (Join-Path $Portable 'licenses') -ItemType Directory -Force | Out-Null
  Copy-Item docs/soundcraft-integration (Join-Path $Portable 'docs/soundcraft-integration') -Recurse
  Copy-Item docs/SOUNDCRAFT-NOTICE.txt (Join-Path $Portable 'licenses/SOUNDCRAFT-NOTICE.txt')
  Copy-Item docs/DEV9-NOTICES.txt (Join-Path $Portable 'licenses/DEV9-NOTICES.txt')
  Copy-Item docs/THIRD_PARTY_LICENSES.txt (Join-Path $Portable 'licenses/THIRD_PARTY_LICENSES.txt')
  Copy-Item separation/vendor/DEMUCS-MODEL-LICENSE (Join-Path $Portable 'licenses/DEMUCS-MODEL-LICENSE')
  Compress-Archive -Path "$Portable/*" -DestinationPath "release/YCS-Music-DAW-Portable-$Version.zip" -Force
  ./scripts/verify-ycs-windows.ps1 -Installer $Setup -Portable $Portable -Version $Version
  $manifest = @{
    version = $Version; status = 'development candidate, not final'
    commit = $env:GITHUB_SHA; workflow_run = $env:GITHUB_RUN_ID
    native_build = $true; console_routing_automation_packaged_e2e = $true; keyboard_mouse_contract_tests = $true; keyboard_mouse_browser_tests = $true; event_separation_native = $true; packaged_model_sha256 = '72b17c42d308982ddb5069bc3bf48b81a5aac4cb6516e4366c0fa7cef6df0064'; windows_core_and_separation_tests = $true
    packaged_portable_e2e = $true; installed_e2e = $true; install_uninstall_verified = $true
    profile = 'Adaptive CPU workers; 8 GB and 16 GB visual presets'; physical_user_16gb_tested = $false; workflow_app_browser_tests = $true; workspace_arrange_persistence = $true; physical_audio_tested = $false; lenovo_tested = $false
    golden_in_ci = $false; ace_step = 'Disabled'
    encoded_export = @{
      flac_pcm24_verified = $true; mp3_192kbps_verified = $true
      decoded_output_metered = $true; cpu_only = $true
      codec_sha256 = (Get-FileHash runtime/ffmpeg/ffmpeg.exe -Algorithm SHA256).Hash.ToLowerInvariant()
      codec_bytes = (Get-Item runtime/ffmpeg/ffmpeg.exe).Length
      corresponding_sources_included = $true
    }
    artifacts = @(Get-ChildItem release -File | ForEach-Object {
      @{ name = $_.Name; sha256 = (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant(); bytes = $_.Length }
    })
  }
  $manifest | ConvertTo-Json -Depth 6 | Set-Content release/WINDOWS-BUILD-MANIFEST.json -Encoding utf8
  Get-ChildItem release -File | Where-Object Name -ne 'SHA256SUMS.txt' | ForEach-Object {
    '{0}  {1}' -f (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant(), $_.Name
  } | Set-Content release/SHA256SUMS.txt -Encoding ascii
} finally {
  Stop-Transcript | Out-Null
}
