param(
  [Parameter(Mandatory=$true)][string]$Executable,
  [Parameter(Mandatory=$true)][string]$Model,
  [Parameter(Mandatory=$true)][string]$InputFile,
  [Parameter(Mandatory=$true)][string]$NewOutput,
  [Parameter(Mandatory=$true)][string]$ReportPrefix
)
# PowerShell 7. Real Windows process evidence; no estimated or hardcoded timings.
$ErrorActionPreference = 'Stop'
$Executable = (Resolve-Path -LiteralPath $Executable).Path
$Model = (Resolve-Path -LiteralPath $Model).Path
$InputFile = (Resolve-Path -LiteralPath $InputFile).Path
$NewOutput = [IO.Path]::GetFullPath($NewOutput)
$ReportPrefix = [IO.Path]::GetFullPath($ReportPrefix)
if (Test-Path -LiteralPath $NewOutput) { throw 'Output must be a new directory.' }
[IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($ReportPrefix)) | Out-Null
$Info = [Diagnostics.ProcessStartInfo]::new($Executable)
$Info.UseShellExecute = $false
$Info.RedirectStandardOutput = $true
$Info.RedirectStandardError = $true
foreach ($Arg in @($Model,$InputFile,$NewOutput,"$ReportPrefix.stages.json")) {$Info.ArgumentList.Add($Arg)}
$Timer = [Diagnostics.Stopwatch]::StartNew()
$Process = [Diagnostics.Process]::Start($Info)
$Stdout = $Process.StandardOutput.ReadToEndAsync()
$Stderr = $Process.StandardError.ReadToEndAsync()
$Samples = [Collections.Generic.List[object]]::new()
$LastCpu = 0.0; $LastTime = 0.0
while (-not $Process.HasExited) {
  try {
    $Process.Refresh()
    $Time = $Timer.Elapsed.TotalSeconds; $Cpu = $Process.TotalProcessorTime.TotalSeconds
    $Samples.Add(@{elapsed_seconds=$Time;rss_mb=$Process.WorkingSet64/1MB;cpu_percent_one_core=100*($Cpu-$LastCpu)/[Math]::Max(0.001,$Time-$LastTime)})
    $LastCpu=$Cpu; $LastTime=$Time
  } catch [InvalidOperationException] { }
  Start-Sleep -Milliseconds 250
}
$Process.WaitForExit(); $Timer.Stop()
[IO.File]::WriteAllText("$ReportPrefix.log",$Stdout.Result+"`n"+$Stderr.Result)
$CpuInfo = @(Get-CimInstance Win32_Processor)
$Result = @{
  platform='Windows'; os=[Environment]::OSVersion.VersionString
  wall_seconds=$Timer.Elapsed.TotalSeconds; exit_code=$Process.ExitCode
  hardware=@{cpu=@($CpuInfo.Name); physical_cores=($CpuInfo.NumberOfCores|Measure-Object -Sum).Sum;logical_cores=($CpuInfo.NumberOfLogicalProcessors|Measure-Object -Sum).Sum}
  peak_ram_mb=($Samples.rss_mb|Measure-Object -Maximum).Maximum
  mean_ram_mb=($Samples.rss_mb|Measure-Object -Average).Average
  mean_cpu_percent_one_core=($Samples.cpu_percent_one_core|Measure-Object -Average).Average
  max_cpu_percent_one_core=($Samples.cpu_percent_one_core|Measure-Object -Maximum).Maximum
  measurement_valid=($Samples.Count -gt 1); samples=$Samples
}
$Result|ConvertTo-Json -Depth 8|Set-Content -LiteralPath "$ReportPrefix.resources.json" -Encoding utf8
exit $Process.ExitCode
