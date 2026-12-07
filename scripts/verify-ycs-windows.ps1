param([Parameter(Mandatory)][string]$Installer, [Parameter(Mandatory)][string]$Portable, [Parameter(Mandatory)][string]$Version)
$ErrorActionPreference = 'Stop'
$Evidence = Join-Path $PWD 'qa-output'
$InstallPath = Join-Path $env:LOCALAPPDATA ('YCS Music DAW ação QA ' + [guid]::NewGuid().ToString('N'))

function Invoke-PackagedE2E([string]$Exe, [string]$Name) {
  $Output = Join-Path $Evidence ($Name + '-e2e.json')
  $Process = Start-Process -FilePath $Exe -ArgumentList @('--ycs-e2e-output', ('"' + $Output + '"')) -WorkingDirectory $env:TEMP -PassThru
  if (-not $Process.WaitForExit(600000)) { $Process.Kill(); throw "$Name E2E timed out" }
  $Process.WaitForExit()
  if ($Process.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $Output)) { throw "$Name E2E failed (exit $($Process.ExitCode))" }
  $Report = Get-Content -LiteralPath $Output -Raw | ConvertFrom-Json
  foreach ($Field in @('create', 'pcm_independent', 'midi_edit', 'midi_undo_redo_audio', 'audio_clip_edit', 'source_preserved', 'save_reopen', 'midi_export', 'wav_export', 'flac_export', 'mp3_export', 'packaged_composer', 'packaged_python', 'packaged_separation_model', 'event_separation', 'separation_undo_redo_reopen')) {
    if ($Report.$Field -ne $true) { throw "$Name E2E missing $Field" }
  }
  foreach ($Field in @('two_imports','track_gain_pan_eq','bus_sends_automation','undo_redo_sample_exact','stale_transaction_rejected','save_reopen_sample_exact')) {
    if ($Report.console_e2e.$Field -ne $true) { throw "$Name console E2E missing $Field" }
  }
  if ($Report.source_fallback -ne $false -or $Report.native_os -ne 'windows' -or $Report.wav_peak_linear -lt 0.01) { throw "$Name E2E invalid" }
  Write-Host "$Name packaged E2E passed; WAV peak $($Report.wav_peak_linear)"
  Write-Host "$Name event separation: $($Report.event_separation_seconds) seconds; fixture: $($Report.separation_fixture)"
}

Invoke-PackagedE2E (Join-Path $Portable 'YCS Music DAW.exe') 'portable'
$Installed = $false
$Uninstalled = $false
try {
  # NSIS requires /D as the final argument, unquoted even when it has spaces.
  $Setup = Start-Process -FilePath $Installer -ArgumentList @('/S', "/D=$InstallPath") -PassThru
  if (-not $Setup.WaitForExit(180000)) { $Setup.Kill(); throw 'Installer timed out' }
  $Setup.WaitForExit()
  if ($Setup.ExitCode -ne 0) { throw "Installer failed: $($Setup.ExitCode)" }
  $Exe = Join-Path $InstallPath 'stempilot-ai-studio.exe'
  if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) { throw 'Installed executable absent' }
  $Installed = $true
  foreach ($Relative in @('licenses/SOUNDCRAFT-NOTICE.txt', 'docs/soundcraft-integration/SOUNDCRAFT_REA_AUDIT.md', 'docs/ycs-cubase-parity/USER_GUIDE.md', 'licenses/DEMUCS-MODEL-LICENSE', 'models/ggml-model-htdemucs-4s-f16.bin', 'composer/worker.py', 'runtime/python/python.exe', 'runtime/python/LICENSE.txt', 'runtime/ffmpeg/ffmpeg.exe', 'runtime/ffmpeg/CODECS-NOTICE.txt', 'licenses/THIRD_PARTY_LICENSES.txt')) {
    if (-not (Test-Path -LiteralPath (Join-Path $InstallPath $Relative) -PathType Leaf)) { throw "Installed resource absent: $Relative" }
  }
  Invoke-PackagedE2E $Exe 'installed'
  $App = Start-Process -FilePath $Exe -WorkingDirectory $env:TEMP -PassThru
  $Opened = $false
  try {
    for ($Attempt = 0; $Attempt -lt 30; $Attempt++) {
      Start-Sleep -Seconds 1
      $App.Refresh()
      if ($App.HasExited) { throw 'Installed app exited during startup' }
      if ($App.MainWindowHandle -ne 0) { $Opened = $true; break }
    }
    if (-not $Opened) { throw 'Installed native window absent' }
    $Title = $App.MainWindowTitle
    $App.CloseMainWindow() | Out-Null
    if (-not $App.WaitForExit(10000)) { throw 'Installed app did not close gracefully' }
  } finally {
    $App.Refresh()
    if (-not $App.HasExited) { $App.Kill(); $App.WaitForExit() }
  }
} finally {
  $Uninstallers = @(Get-ChildItem -LiteralPath $InstallPath -Filter '*uninstall*.exe' -File -ErrorAction SilentlyContinue)
  if ($Uninstallers.Count -eq 1) {
    $Remove = Start-Process -FilePath $Uninstallers[0].FullName -ArgumentList '/S' -PassThru
    if (-not $Remove.WaitForExit(60000)) { $Remove.Kill(); throw 'Uninstaller timed out' }
    for ($Attempt = 0; $Attempt -lt 20 -and (Test-Path -LiteralPath (Join-Path $InstallPath 'stempilot-ai-studio.exe')); $Attempt++) { Start-Sleep -Seconds 1 }
    $Uninstalled = -not (Test-Path -LiteralPath (Join-Path $InstallPath 'stempilot-ai-studio.exe'))
  }
}
if (-not $Installed -or -not $Uninstalled) { throw 'Install/uninstall verification incomplete' }
@{
  version = $Version
  installer_sha256 = (Get-FileHash -LiteralPath $Installer -Algorithm SHA256).Hash.ToLowerInvariant()
  portable_e2e = $true; installed = $Installed; installed_e2e = $true
  native_window_opened = $Opened; window_title = $Title
  closed_gracefully = $true; uninstalled = $Uninstalled; unicode_and_spaces_install_path = $true
  physical_playback = 'pending'; physical_recording = 'pending'; lenovo_hardware = 'pending'
  host = [Environment]::OSVersion.VersionString
} | ConvertTo-Json | Set-Content (Join-Path $Evidence 'windows-installer-smoke.json') -Encoding utf8
Write-Host 'Windows installer, packaged composer, native window and uninstall verified'
