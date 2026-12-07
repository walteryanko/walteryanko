$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
$ReleaseJson = node scripts/release-version.mjs --json
if ($LASTEXITCODE) { throw 'Release version validation failed' }
$Release = $ReleaseJson | ConvertFrom-Json
$Version = $Release.version
$BundleName = $Release.bundleName
$Model = 'models/ggml-model-htdemucs-4s-f16.bin'
$Expected = '72b17c42d308982ddb5069bc3bf48b81a5aac4cb6516e4366c0fa7cef6df0064'
if ((Get-FileHash $Model -Algorithm SHA256).Hash.ToLowerInvariant() -ne $Expected) { throw 'Modelo ausente ou corrompido' }
npm ci
if ($LASTEXITCODE) { exit $LASTEXITCODE }
node --test scripts/test-workspace-layout.mjs scripts/test-visual-mix.mjs scripts/test-spectrum.mjs
if ($LASTEXITCODE) { exit $LASTEXITCODE }
cargo test --locked --release -p stempilot-core -p stempilot-separation
if ($LASTEXITCODE) { exit $LASTEXITCODE }
npm run tauri -- build --bundles nsis,msi
if ($LASTEXITCODE) { exit $LASTEXITCODE }
New-Item release -ItemType Directory -Force | Out-Null
$Installer = "target/release/bundle/nsis/${BundleName}-setup.exe"
if (-not (Test-Path -LiteralPath $Installer -PathType Leaf)) { throw "Expected NSIS installer missing: $Installer" }
# WiX appends its language (en-US by default); require one exact-version x64 package.
$Msi = @(Get-ChildItem 'target/release/bundle/msi' -Filter "${BundleName}_*.msi" -File)
if ($Msi.Count -ne 1) { throw "Expected exactly one $Version x64 MSI; found $($Msi.Count)" }
Copy-Item -LiteralPath $Installer -Destination "release/StemPilot-AI-Studio-v${Version}-Setup.exe"
Copy-Item -LiteralPath $Msi[0].FullName -Destination "release/StemPilot-AI-Studio-v${Version}.msi"
Write-Output 'Windows installers created in release/'
