# Measures one headless fn8-native run: memory, CPU time per second, GPU engine use, and the
# time from process start to the first frame. Nothing shows on the desktop: the process is a
# console program started hidden, and it draws into memory.
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File crates/fn8-native/scripts/measure.ps1 `
#     -Exe target/release/fn8-native.exe -Arguments "bench idle 20" -Out scratch/n1/idle
#
# The FFmpeg DLLs must be on PATH (scripts/with-dev-path.cmd sets it for cargo runs).

param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [Parameter(Mandatory = $true)][string]$Arguments,
    [Parameter(Mandatory = $true)][string]$Out,
    [int]$WarmupSeconds = 3
)

$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force -Path (Split-Path $Out) | Out-Null
$stdout = "$Out.stdout.txt"
$stderr = "$Out.stderr.txt"
Remove-Item -ErrorAction SilentlyContinue $stdout, $stderr

$clock = [System.Diagnostics.Stopwatch]::StartNew()
$p = Start-Process -FilePath $Exe -ArgumentList $Arguments -WindowStyle Hidden -PassThru `
    -RedirectStandardOutput $stdout -RedirectStandardError $stderr
$firstFrameMs = $null
while (-not $p.HasExited -and $clock.Elapsed.TotalSeconds -lt 30) {
    if ((Test-Path $stdout) -and (Select-String -Path $stdout -Pattern 'first_frame_ms' -Quiet)) {
        $firstFrameMs = $clock.Elapsed.TotalMilliseconds
        break
    }
    Start-Sleep -Milliseconds 5
}

Start-Sleep -Seconds $WarmupSeconds
$samples = @()
$gpu = @()
$p.Refresh()
$cpu0 = $p.TotalProcessorTime.TotalSeconds
$t0 = $clock.Elapsed.TotalSeconds
while (-not $p.HasExited) {
    $engines = $null
    $tick = [System.Diagnostics.Stopwatch]::StartNew()
    try {
        # A process without a GPU device has no "GPU Engine" instance: no sample, no error.
        $engines = Get-Counter -Counter "\GPU Engine(pid_$($p.Id)_*)\Utilization Percentage" `
            -SampleInterval 1 -MaxSamples 1 -ErrorAction Stop
    } catch {
        $engines = $null
    }
    $rest = 1000 - $tick.ElapsedMilliseconds
    if ($rest -gt 0) { Start-Sleep -Milliseconds $rest }
    if ($p.HasExited) { break }
    $p.Refresh()
    $sum = 0.0
    $count = 0
    if ($engines) {
        foreach ($s in $engines.CounterSamples) { $sum += $s.CookedValue; $count += 1 }
    }
    $gpu += [pscustomobject]@{ percent = $sum; engines = $count }
    $samples += [pscustomobject]@{
        t = $clock.Elapsed.TotalSeconds
        private = $p.PrivateMemorySize64
        working = $p.WorkingSet64
        cpu = $p.TotalProcessorTime.TotalSeconds
    }
}
$p.WaitForExit()

$last = $samples[-1]
$span = $last.t - $t0
$result = [pscustomobject]@{
    arguments = $Arguments
    first_frame_wall_ms = [math]::Round($firstFrameMs, 1)
    samples = $samples.Count
    private_mb_avg = [math]::Round(($samples | Measure-Object private -Average).Average / 1MB, 1)
    private_mb_max = [math]::Round(($samples | Measure-Object private -Maximum).Maximum / 1MB, 1)
    working_mb_avg = [math]::Round(($samples | Measure-Object working -Average).Average / 1MB, 1)
    working_mb_max = [math]::Round(($samples | Measure-Object working -Maximum).Maximum / 1MB, 1)
    cpu_ms_per_s = [math]::Round(($last.cpu - $cpu0) / $span * 1000, 1)
    gpu_percent_max = [math]::Round(($gpu | Measure-Object percent -Maximum).Maximum, 2)
    gpu_engine_instances_max = ($gpu | Measure-Object engines -Maximum).Maximum
    exit_code = $p.ExitCode
}
$result | ConvertTo-Json | Set-Content "$Out.json"
$result | ConvertTo-Json
Get-Content $stdout
