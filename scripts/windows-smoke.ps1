$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
$ReleaseJson = node scripts/release-version.mjs --json
if ($LASTEXITCODE) { throw 'Release version validation failed' }
$Release = $ReleaseJson | ConvertFrom-Json
$Version = $Release.version
$Installer = Join-Path (Get-Location) "target/release/bundle/nsis/$($Release.bundleName)-setup.exe"
if (-not (Test-Path -LiteralPath $Installer -PathType Leaf)) { throw "Expected NSIS installer missing: $Installer" }
$InstallPath = Join-Path $env:LOCALAPPDATA 'StemPilot-AI-Studio-QA'
$Evidence = Join-Path (Get-Location) 'qa-output'
New-Item $Evidence -ItemType Directory -Force | Out-Null
$Setup = Start-Process -FilePath $Installer -ArgumentList @('/S',"/D=$InstallPath") -Wait -PassThru
if ($Setup.ExitCode -ne 0) { throw "Installer exit: $($Setup.ExitCode)" }
$Exe = Join-Path $InstallPath 'stempilot-ai-studio.exe'
if (-not (Test-Path $Exe)) { throw "Installed executable missing: $Exe" }
$InstalledVersion = (Get-Item -LiteralPath $Exe).VersionInfo
$NumericVersion = $Version.Split('-')[0].Split('.')
if ($InstalledVersion.FileMajorPart -ne [int]$NumericVersion[0] -or $InstalledVersion.FileMinorPart -ne [int]$NumericVersion[1] -or $InstalledVersion.FileBuildPart -ne [int]$NumericVersion[2]) { throw "Installed numeric version differs from $Version" }
if ($InstalledVersion.ProductVersion -ne $Version) { throw "Installed product version differs from $Version (found $($InstalledVersion.ProductVersion))" }
$Model = Join-Path $InstallPath 'models/ggml-model-htdemucs-4s-f16.bin'
if (-not (Test-Path $Model)) { throw 'Installed separation model missing' }
if ((Get-FileHash $Model -Algorithm SHA256).Hash.ToLowerInvariant() -ne '72b17c42d308982ddb5069bc3bf48b81a5aac4cb6516e4366c0fa7cef6df0064') { throw 'Installed model integrity failure' }
$SelfTestPath = Join-Path $Evidence ('self-test-' + [guid]::NewGuid().ToString() + '.json')
$SelfTest = Start-Process -FilePath $Exe -ArgumentList @('--self-test-output', ('"' + $SelfTestPath + '"')) -PassThru
if (-not $SelfTest.WaitForExit(60000)) { $SelfTest.Kill(); throw 'Self-test timeout' }
if ($SelfTest.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $SelfTestPath)) { throw 'Installed self-test failed' }
$Diagnostic = Get-Content -LiteralPath $SelfTestPath -Raw | ConvertFrom-Json
if (-not $Diagnostic.self_tests.master_bypass -or -not $Diagnostic.self_tests.loudness_calibration -or -not $Diagnostic.model_integrity) { throw 'Invalid self-test evidence' }
$App = Start-Process -FilePath $Exe -PassThru
$Opened = $false
for ($Attempt = 0; $Attempt -lt 30; $Attempt++) {
  Start-Sleep -Seconds 1
  $App.Refresh()
  if ($App.HasExited) { throw 'Installed app terminated during startup' }
  if ($App.MainWindowHandle -ne 0) { $Opened = $true; break }
}
if (-not $Opened) { throw 'No visible native application window after 30 seconds' }
$Title = $App.MainWindowTitle
$App.CloseMainWindow() | Out-Null
if (-not $App.WaitForExit(10000)) { $App.Kill(); throw 'Application did not close gracefully' }
$Uninstall = @(Get-ChildItem $InstallPath -Filter '*uninstall*.exe' -File)
if ($Uninstall.Count -ne 1) { throw "Expected exactly one uninstaller; found $($Uninstall.Count)" }
$Removed = Start-Process -FilePath $Uninstall[0].FullName -ArgumentList '/S' -PassThru -Wait
Start-Sleep -Seconds 2
if ($Removed.ExitCode -ne 0 -or (Test-Path $Exe)) { throw 'Uninstall failed' }
@{
  version = $Version
  installer_filename = [System.IO.Path]::GetFileName($Installer)
  installer_sha256 = (Get-FileHash $Installer -Algorithm SHA256).Hash
  installed = $true
  installed_self_test = $true
  self_test_report = [System.IO.Path]::GetFileName($SelfTestPath)
  model_hash_verified = $true
  app_opened = $Opened
  window_title = $Title
  closed_gracefully = $true
  uninstalled = $true
  host = [System.Environment]::OSVersion.VersionString
  full_interactive_audio_acceptance = 'Requires manual producer QA on Windows 11/10 with an audio device'
  live_openai = 'Not executed; no paid API requests in CI'
} | ConvertTo-Json | Set-Content (Join-Path $Evidence 'windows-installer-smoke.json')
