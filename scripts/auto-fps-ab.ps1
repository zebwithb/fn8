<#
.SYNOPSIS
  Automatic FPS A/B test of fn8 with the synthetic game fn8-bench. Runs only while the owner is away.

.DESCRIPTION
  Modes:
    1. Run (default): waits until the PC is idle, then runs the A/B test.
       A = fn8-bench alone. B = fn8-bench while the M0 spike captures the screen (live mode).
       C = fn8-bench while fn8.exe records the synthetic kill feed with the highlights on
       (--synthetic --kill-feed, highlights.enabled and Kill on in a temp config: an
       automatic save about each 12 s; no screen capture). Order per load (heavy, then
       light): A B C A B C A B C. Then 2 exclusive fullscreen runs with the spike (native
       mode, then 1920x1080). Enforces the PLAN section 7 limits on the heavy load (A against
       B); the leg C has no limit, the summary reports it. Writes JSON files and summary.md to
       scratch\auto-perf\<date-time>\.
    2. -SelfTest: runs the compare and limit logic on scripts\auto-fps-fixtures\ and exits 1
       on a wrong result.
    3. -WhatIf: prints the plan and starts nothing.

  The script builds nothing. It starts nothing until its checks pass: release binaries exist,
  no keyboard or mouse input for -WaitIdleMinutes, no cargo.exe or rustc.exe, and total CPU
  load at or below 10% over 60 s.

  Exit codes: 0 = all heavy limits met, 1 = a limit exceeded or an error, 2 = did not start
  (missing binaries, or no idle time within -MaxWaitHours), 3 = the owner came back.

  Average FPS and 1% low use the definitions of scripts\perf-ab.ps1: all frame times of a
  label are pooled, average FPS = 1000 / mean frame time, 1% low = 1000 / the sorted frame
  time at index min(n - 1, floor(0.99 * n)).

  See docs\auto-tests.md.

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\auto-fps-ab.ps1 -SelfTest

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\auto-fps-ab.ps1 -WhatIf

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\auto-fps-ab.ps1 -WaitIdleMinutes 5 -MaxWaitHours 8

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\auto-fps-ab.ps1 -Fn8Exe <folder of the package>\fn8.exe
#>
[CmdletBinding(SupportsShouldProcess = $true, DefaultParameterSetName = 'Run')]
param(
    [Parameter(ParameterSetName = 'Run')]
    [ValidateRange(0, 240)]
    [int]$WaitIdleMinutes = 5,

    [Parameter(ParameterSetName = 'Run')]
    [ValidateRange(0, 48)]
    [double]$MaxWaitHours = 8,

    [Parameter(ParameterSetName = 'Run')]
    [ValidateRange(3, 10)]
    [int]$Rounds = 5,

    [Parameter(ParameterSetName = 'Run')]
    [ValidateRange(5, 600)]
    [int]$Seconds = 45,

    [Parameter(ParameterSetName = 'Run')]
    [ValidateRange(0, 60)]
    [int]$Warmup = 5,

    [Parameter(ParameterSetName = 'Run')]
    [string]$Out = '',

    # The fn8.exe of the leg C (default: target\release\fn8.exe). A packaged fn8.exe works:
    # the leg needs no file of the repository.
    [Parameter(ParameterSetName = 'Run')]
    [string]$Fn8Exe = '',

    [Parameter(Mandatory = $true, ParameterSetName = 'SelfTest')]
    [switch]$SelfTest
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

# PLAN.md section 7 limits, enforced on the heavy load. 1 MB = 1,000,000 bytes.
$script:LimitFpsCostPct   = 3.0
$script:LimitLow1CostPct  = 5.0
$script:LimitSpikeCpuPct  = 1.0
$script:LimitSpikeMemMB   = 150.0

# Idle checks before the start.
$script:MaxCpuLoadPct     = 10.0
$script:CpuWindowSeconds  = 60

# Timing of a B run: the spike starts this long before the bench and stops after it.
$script:SpikeLeadSeconds  = 3
$script:SpikeTailSeconds  = 3
# Bench start-up (device, window, swap chain) that the spike must cover too.
$script:BenchStartSeconds = 2
$script:ExclusiveSeconds  = 15
$script:ExclusiveWarmup   = 2
$script:PauseSeconds      = 2

$script:RepoRoot  = Split-Path -Parent $PSScriptRoot
$script:Invariant = [System.Globalization.CultureInfo]::InvariantCulture
$script:FfmpegBin = Join-Path $script:RepoRoot '.dev\ffmpeg-8.1.3-lgpl-shared-20261130\bin'

function F {
    param([double]$Value, [int]$Digits = 2)
    return $Value.ToString("F$Digits", $script:Invariant)
}

# ---------------------------------------------------------------------------------------------
# Compare logic (used by -SelfTest and after a run)
# ---------------------------------------------------------------------------------------------

function Read-FrameTimes {
    param([Parameter(Mandatory = $true)][string]$Path)
    $text = [System.IO.File]::ReadAllText($Path).Trim()
    $text = $text.TrimStart('[').TrimEnd(']')
    $list = New-Object 'System.Collections.Generic.List[double]'
    if ($text.Length -eq 0) { return , $list }
    foreach ($part in $text.Split(',')) {
        [double]$v = 0.0
        if ([double]::TryParse($part.Trim(), [System.Globalization.NumberStyles]::Float, $script:Invariant, [ref]$v)) {
            if ($v -gt 0.0) { $list.Add($v) }
        }
    }
    return , $list
}

function Measure-FrameTimes {
    # Same definitions as perf-ab.ps1 Measure-LabelFrameStats.
    param([Parameter(Mandatory = $true)][System.Collections.Generic.List[double]]$Times)
    if ($Times.Count -eq 0) { return $null }
    $sorted = $Times.ToArray()
    [Array]::Sort($sorted)
    $count = $sorted.Length
    $sum = 0.0
    foreach ($t in $sorted) { $sum += $t }
    $meanMs = $sum / $count
    $p99Idx = [Math]::Min($count - 1, [int][Math]::Floor(0.99 * $count))
    $p99Ms = $sorted[$p99Idx]
    return [PSCustomObject]@{
        Frames  = $count
        AvgFps  = 1000.0 / $meanMs
        Low1Fps = 1000.0 / $p99Ms
        MeanMs  = $meanMs
        P99Ms   = $p99Ms
    }
}

function Get-RunFiles {
    param([string]$Folder, [string]$Load, [string]$Side, [string]$Suffix)
    return @(Get-ChildItem -LiteralPath $Folder -Filter "$Load-$Side-*.$Suffix" -File -ErrorAction SilentlyContinue | Sort-Object Name)
}

function Measure-Side {
    param([string]$Folder, [string]$Load, [string]$Side)
    $files = @(Get-RunFiles -Folder $Folder -Load $Load -Side $Side -Suffix 'frames.json')
    if ($files.Count -eq 0) { return $null }
    $pooled = New-Object 'System.Collections.Generic.List[double]'
    $perRound = @()
    foreach ($f in $files) {
        $times = Read-FrameTimes -Path $f.FullName
        $pooled.AddRange($times)
        $stats = Measure-FrameTimes -Times $times
        if ($null -ne $stats) {
            $perRound += [PSCustomObject]@{ File = $f.Name; AvgFps = $stats.AvgFps; Low1Fps = $stats.Low1Fps; Frames = $stats.Frames }
        }
    }
    $total = Measure-FrameTimes -Times $pooled
    if ($null -eq $total) { return $null }
    return [PSCustomObject]@{ Total = $total; Rounds = $perRound }
}

function Get-JsonProperty {
    param($Object, [string]$Name)
    if ($null -eq $Object) { return $null }
    $prop = $Object.PSObject.Properties[$Name]
    if ($null -eq $prop) { return $null }
    # The comma keeps an array value (for example a REG_BINARY byte[]) from unrolling.
    return , $prop.Value
}

function Measure-SpikeSamples {
    # Mean CPU and peak working set of the recorder of a side (B: the spike, C: fn8.exe with
    # the highlights) over the samples taken while the bench ran.
    param([string]$Folder, [string]$Load, [string]$Side = 'B')
    $files = @(Get-RunFiles -Folder $Folder -Load $Load -Side $Side -Suffix 'samples.json')
    if ($files.Count -eq 0) { return $null }
    $count = 0
    $cpuSum = 0.0
    $cpuMax = 0.0
    $wsMax = 0.0
    foreach ($f in $files) {
        # No @(): Windows PowerShell 5.1 emits a JSON array as one object; foreach unrolls it.
        $samples = Get-Content -LiteralPath $f.FullName -Raw | ConvertFrom-Json
        foreach ($s in $samples) {
            if ((Get-JsonProperty $s 'phase') -ne 'bench') { continue }
            if (-not [bool](Get-JsonProperty $s 'running')) { continue }
            $cpu = [double](Get-JsonProperty $s 'cpu_pct')
            $ws = [double](Get-JsonProperty $s 'ws_mb')
            $count++
            $cpuSum += $cpu
            if ($cpu -gt $cpuMax) { $cpuMax = $cpu }
            if ($ws -gt $wsMax) { $wsMax = $ws }
        }
    }
    if ($count -eq 0) { return $null }
    return [PSCustomObject]@{ Samples = $count; MeanCpuPct = $cpuSum / $count; MaxCpuPct = $cpuMax; MaxWorkingSetMB = $wsMax }
}

# Two-sided 95% Student t quantiles for 2 to 9 degrees of freedom; 2.228 (df = 10) above that.
$script:T95 = @{ 2 = 4.303; 3 = 3.182; 4 = 2.776; 5 = 2.571; 6 = 2.447; 7 = 2.365; 8 = 2.306; 9 = 2.262 }

function Measure-RoundCostCi {
    # Paired cost of each round (A-i against B-i, run next to each other) and its 95% interval.
    # Null with fewer than 3 pairs: the interval is not meaningful.
    param($A, $B)
    $n = [Math]::Min(@($A.Rounds).Count, @($B.Rounds).Count)
    if ($n -lt 3) { return $null }
    $costs = @()
    for ($i = 0; $i -lt $n; $i++) {
        $costs += (($A.Rounds[$i].AvgFps - $B.Rounds[$i].AvgFps) / $A.Rounds[$i].AvgFps) * 100.0
    }
    $mean = ($costs | Measure-Object -Average).Average
    $ss = 0.0
    foreach ($c in $costs) { $ss += ($c - $mean) * ($c - $mean) }
    $sd = [Math]::Sqrt($ss / ($n - 1))
    $t = $(if ($script:T95.ContainsKey($n - 1)) { $script:T95[$n - 1] } else { 2.228 })
    $half = $t * $sd / [Math]::Sqrt($n)
    return [PSCustomObject]@{ Rounds = $n; CostsPct = $costs; MeanPct = $mean; SdPct = $sd; LowerPct = $mean - $half; UpperPct = $mean + $half }
}

function Invoke-AbCompare {
    param([Parameter(Mandatory = $true)][string]$Folder)

    $reasons = New-Object 'System.Collections.Generic.List[string]'
    $details = New-Object 'System.Collections.Generic.List[string]'
    $loads = [ordered]@{}

    foreach ($load in @('heavy', 'light')) {
        $a = Measure-Side -Folder $Folder -Load $load -Side 'A'
        $b = Measure-Side -Folder $Folder -Load $load -Side 'B'
        $spike = Measure-SpikeSamples -Folder $Folder -Load $load
        $entry = [ordered]@{ A = $a; B = $b; Spike = $spike; FpsCostPct = $null; Low1CostPct = $null; Ci = $null; C = $null; Fn8 = $null; CFpsCostPct = $null; CLow1CostPct = $null; CSaves = $null }
        if ($null -eq $a) { $reasons.Add("MISSING_DATA_$($load.ToUpperInvariant())_A"); $details.Add("No $load-A-*.frames.json in '$Folder'.") }
        if ($null -eq $b) { $reasons.Add("MISSING_DATA_$($load.ToUpperInvariant())_B"); $details.Add("No $load-B-*.frames.json in '$Folder'.") }
        if ($null -eq $spike) { $reasons.Add("MISSING_SPIKE_SAMPLES_$($load.ToUpperInvariant())"); $details.Add("No spike samples taken while the $load bench ran.") }
        if ($null -ne $a -and $null -ne $b) {
            $entry.FpsCostPct = (($a.Total.AvgFps - $b.Total.AvgFps) / $a.Total.AvgFps) * 100.0
            $entry.Low1CostPct = (($a.Total.Low1Fps - $b.Total.Low1Fps) / $a.Total.Low1Fps) * 100.0
            $entry.Ci = Measure-RoundCostCi -A $a -B $b
        }
        # Leg C (fn8.exe with the highlights): optional, no limit. A folder of an older run
        # has no C files.
        $c = Measure-Side -Folder $Folder -Load $load -Side 'C'
        if ($null -ne $c) {
            $entry.C = $c
            $entry.Fn8 = Measure-SpikeSamples -Folder $Folder -Load $load -Side 'C'
            if ($null -ne $a) {
                $entry.CFpsCostPct = (($a.Total.AvgFps - $c.Total.AvgFps) / $a.Total.AvgFps) * 100.0
                $entry.CLow1CostPct = (($a.Total.Low1Fps - $c.Total.Low1Fps) / $a.Total.Low1Fps) * 100.0
            }
            $saves = 0
            foreach ($f in @(Get-RunFiles -Folder $Folder -Load $load -Side 'C' -Suffix 'fn8.json')) {
                $saves += [int](Get-JsonProperty (Get-Content -LiteralPath $f.FullName -Raw | ConvertFrom-Json) 'highlight_saves')
            }
            $entry.CSaves = $saves
        }
        $loads[$load] = [PSCustomObject]$entry
    }

    # Limits apply to the heavy (GPU-limited) load only.
    $heavy = $loads['heavy']
    if ($null -ne $heavy.FpsCostPct -and $heavy.FpsCostPct -gt $script:LimitFpsCostPct) {
        $reasons.Add('LIMIT_FPS_COST')
        $details.Add(("Heavy load: fn8 FPS cost {0}% exceeds {1}%." -f (F $heavy.FpsCostPct), (F $script:LimitFpsCostPct 1)))
    } elseif ($null -ne $heavy.Ci -and $heavy.Ci.UpperPct -gt $script:LimitFpsCostPct) {
        # The mean is inside the limit, but the round-to-round spread does not exclude a breach.
        $reasons.Add('INCONCLUSIVE_FPS_COST')
        $details.Add(("Heavy load: fn8 FPS cost {0}% is inside {1}%, but the 95% interval of the {2} paired rounds reaches {3}%. Run more rounds or a quieter PC." -f (F $heavy.FpsCostPct), (F $script:LimitFpsCostPct 1), $heavy.Ci.Rounds, (F $heavy.Ci.UpperPct)))
    }
    if ($null -ne $heavy.Low1CostPct -and $heavy.Low1CostPct -gt $script:LimitLow1CostPct) {
        $reasons.Add('LIMIT_LOW1_COST')
        $details.Add(("Heavy load: fn8 1% low cost {0}% exceeds {1}%." -f (F $heavy.Low1CostPct), (F $script:LimitLow1CostPct 1)))
    }
    if ($null -ne $heavy.Spike) {
        if ($heavy.Spike.MeanCpuPct -gt $script:LimitSpikeCpuPct) {
            $reasons.Add('LIMIT_CPU')
            $details.Add(("Heavy load: spike mean CPU {0}% of all cores exceeds {1}%." -f (F $heavy.Spike.MeanCpuPct), (F $script:LimitSpikeCpuPct 1)))
        }
        if ($heavy.Spike.MaxWorkingSetMB -gt $script:LimitSpikeMemMB) {
            $reasons.Add('LIMIT_MEMORY')
            $details.Add(("Heavy load: spike peak working set {0} MB exceeds {1} MB." -f (F $heavy.Spike.MaxWorkingSetMB 1), (F $script:LimitSpikeMemMB 1)))
        }
    }

    # NVIDIA Instant Replay: when it records, the A runs are not "recorder off".
    $irState = 'unknown'
    $metaPath = Join-Path $Folder 'meta.json'
    if (Test-Path -LiteralPath $metaPath -PathType Leaf) {
        $meta = Get-Content -LiteralPath $metaPath -Raw | ConvertFrom-Json
        $ir = Get-JsonProperty $meta 'instant_replay'
        $state = Get-JsonProperty $ir 'state'
        if ($null -ne $state) { $irState = [string]$state }
    }
    $gateValid = $null
    if ($irState -eq 'off') { $gateValid = $true }
    if ($irState -eq 'on') { $gateValid = $false }

    return [PSCustomObject]@{
        Passed       = ($reasons.Count -eq 0)
        Reasons      = @($reasons)
        Details      = @($details)
        Loads        = $loads
        InstantReplay = $irState
        GateValid    = $gateValid
    }
}

function Format-Compare {
    param($Result)
    $lines = New-Object 'System.Collections.Generic.List[string]'
    foreach ($load in @('heavy', 'light')) {
        $e = $Result.Loads[$load]
        foreach ($side in @('A', 'B', 'C')) {
            $s = $e.$side
            if ($null -ne $s) {
                $lines.Add(("  {0,-5} {1}  frames={2,7}  avg={3,8} FPS  1%low={4,8} FPS" -f $load, $side, $s.Total.Frames, (F $s.Total.AvgFps), (F $s.Total.Low1Fps)))
            }
        }
        if ($null -ne $e.FpsCostPct) {
            $lines.Add(("  {0,-5} cost: avg {1}%  1% low {2}%" -f $load, (F $e.FpsCostPct), (F $e.Low1CostPct)))
        }
        if ($null -ne $e.Ci) {
            $lines.Add(("  {0,-5} paired rounds: n={1}  mean cost {2}%  95% interval {3}% to {4}%" -f $load, $e.Ci.Rounds, (F $e.Ci.MeanPct), (F $e.Ci.LowerPct), (F $e.Ci.UpperPct)))
        }
        if ($null -ne $e.Spike) {
            $lines.Add(("  {0,-5} spike: cpu mean {1}% (max {2}%)  working set peak {3} MB  samples {4}" -f $load, (F $e.Spike.MeanCpuPct), (F $e.Spike.MaxCpuPct), (F $e.Spike.MaxWorkingSetMB 1), $e.Spike.Samples))
        }
        if ($null -ne $e.CFpsCostPct) {
            $lines.Add(("  {0,-5} C (fn8 with highlights) cost: avg {1}%  1% low {2}%  automatic saves {3}" -f $load, (F $e.CFpsCostPct), (F $e.CLow1CostPct), $e.CSaves))
        }
        if ($null -ne $e.Fn8) {
            $lines.Add(("  {0,-5} fn8: cpu mean {1}% (max {2}%)  working set peak {3} MB  samples {4}" -f $load, (F $e.Fn8.MeanCpuPct), (F $e.Fn8.MaxCpuPct), (F $e.Fn8.MaxWorkingSetMB 1), $e.Fn8.Samples))
        }
    }
    $lines.Add("  NVIDIA Instant Replay: $($Result.InstantReplay)")
    return $lines
}

# ---------------------------------------------------------------------------------------------
# Self-test
# ---------------------------------------------------------------------------------------------

function Invoke-SelfTestMode {
    $fixturesRoot = Join-Path $PSScriptRoot 'auto-fps-fixtures'
    if (-not (Test-Path -LiteralPath $fixturesRoot -PathType Container)) {
        throw "Fixtures folder missing: $fixturesRoot"
    }
    $cases = @(
        @{ Name = 'pass';           ExpectPass = $true;  ExpectReasons = @();                  ExpectGate = $true },
        @{ Name = 'fail-fps-cost';  ExpectPass = $false; ExpectReasons = @('LIMIT_FPS_COST');  ExpectGate = $true },
        @{ Name = 'fail-low1-cost'; ExpectPass = $false; ExpectReasons = @('LIMIT_LOW1_COST'); ExpectGate = $true },
        @{ Name = 'fail-cpu';       ExpectPass = $false; ExpectReasons = @('LIMIT_CPU');       ExpectGate = $true },
        @{ Name = 'fail-memory';    ExpectPass = $false; ExpectReasons = @('LIMIT_MEMORY');    ExpectGate = $true },
        @{ Name = 'fail-inconclusive'; ExpectPass = $false; ExpectReasons = @('INCONCLUSIVE_FPS_COST'); ExpectGate = $true },
        @{ Name = 'instant-replay-on'; ExpectPass = $true; ExpectReasons = @();                ExpectGate = $false }
    )
    $failures = 0
    Write-Host "Running auto-fps-ab self-test against $fixturesRoot"
    foreach ($case in $cases) {
        $caseDir = Join-Path $fixturesRoot $case.Name
        if (-not (Test-Path -LiteralPath $caseDir -PathType Container)) {
            Write-Host "  FAIL  $($case.Name): missing fixture folder $caseDir" -ForegroundColor Red
            $failures++
            continue
        }
        $res = Invoke-AbCompare -Folder $caseDir
        $actual = @($res.Reasons | Sort-Object)
        $expected = @($case.ExpectReasons | Sort-Object)
        $match = ($actual.Count -eq $expected.Count)
        if ($match) {
            for ($i = 0; $i -lt $actual.Count; $i++) {
                if ($actual[$i] -ne $expected[$i]) { $match = $false; break }
            }
        }
        if (($res.Passed -ne $case.ExpectPass) -or (-not $match) -or ($res.GateValid -ne $case.ExpectGate)) {
            Write-Host ("  FAIL  {0}: expected Passed={1} Reasons=[{2}] GateValid={3}, got Passed={4} Reasons=[{5}] GateValid={6}" -f $case.Name, $case.ExpectPass, ($expected -join ','), $case.ExpectGate, $res.Passed, ($actual -join ','), $res.GateValid) -ForegroundColor Red
            foreach ($line in (Format-Compare -Result $res)) { Write-Host "        $line" }
            $failures++
        } else {
            $tag = $(if ($res.Passed) { 'PASS' } else { ($actual -join ',') })
            Write-Host ("  ok    {0,-18} -> {1}, gate valid {2}" -f $case.Name, $tag, $res.GateValid)
        }
    }
    if ($failures -gt 0) {
        Write-Host "$failures self-test case(s) failed." -ForegroundColor Red
        exit 1
    }
    Write-Host "All $($cases.Count) self-test cases passed." -ForegroundColor Green
    exit 0
}

# ---------------------------------------------------------------------------------------------
# NVIDIA Instant Replay state (read only: never changes a setting, never ends a process)
# ---------------------------------------------------------------------------------------------

function Get-InstantReplayState {
    $evidence = New-Object 'System.Collections.Generic.List[string]'
    $state = 'unknown'

    # 1. NVIDIA App overlay settings. The overlay writes this file when Instant Replay is
    #    turned on or off (hotkey or overlay).
    $shareJson = Join-Path $env:LOCALAPPDATA 'NVIDIA Corporation\NVIDIA Overlay\ShareSettings.json'
    if (Test-Path -LiteralPath $shareJson -PathType Leaf) {
        $written = (Get-Item -LiteralPath $shareJson).LastWriteTime.ToString('yyyy-MM-dd HH:mm')
        try {
            $doc = Get-Content -LiteralPath $shareJson -Raw | ConvertFrom-Json
            $video = Get-JsonProperty (Get-JsonProperty $doc 'settings') 'video'
            if ($null -eq $video) { $video = Get-JsonProperty $doc 'video' }
            $ir = Get-JsonProperty $video 'irEnabled'
            if ($ir -is [bool]) {
                $state = $(if ($ir) { 'on' } else { 'off' })
                $evidence.Add("ShareSettings.json video.irEnabled = $($ir.ToString().ToLowerInvariant()) (file written $written)")
            } else {
                $evidence.Add("ShareSettings.json has no video.irEnabled (file written $written)")
            }
        } catch {
            $evidence.Add("ShareSettings.json cannot be read: $($_.Exception.Message)")
        }
    } else {
        $evidence.Add('No NVIDIA Overlay ShareSettings.json (NVIDIA App overlay not installed or never set up)')
    }

    # 2. Registry: only evidence. This value is a cache that does not follow the toggle.
    try {
        $caps = Get-ItemProperty -LiteralPath 'HKCU:\Software\NVIDIA Corporation\Global\ShadowPlay\NVSPCAPS' -ErrorAction Stop
        $raw = Get-JsonProperty $caps 'IsShadowPlayEnabled'
        if ($raw -is [byte[]] -and $raw.Length -ge 1) {
            $evidence.Add("Registry NVSPCAPS IsShadowPlayEnabled = $($raw[0]) (overlay switch; does not follow the Instant Replay toggle)")
        }
    } catch {
        $evidence.Add('No NVSPCAPS registry key')
    }

    # 3. Processes: nvsphelper64.exe is the ShadowPlay capture helper.
    $helper = @(Get-Process -Name 'nvsphelper64' -ErrorAction SilentlyContinue)
    $overlay = @(Get-Process -Name 'NVIDIA Overlay' -ErrorAction SilentlyContinue)
    $evidence.Add("Processes: nvsphelper64.exe x$($helper.Count), NVIDIA Overlay.exe x$($overlay.Count)")
    if ($state -eq 'unknown' -and $helper.Count -eq 0 -and $overlay.Count -eq 0) {
        $state = 'off'
        $evidence.Add('No ShadowPlay helper and no overlay process runs, so Instant Replay cannot record')
    }
    return [PSCustomObject]@{ state = $state; evidence = @($evidence) }
}

# ---------------------------------------------------------------------------------------------
# Native helpers: last input time and system CPU times
# ---------------------------------------------------------------------------------------------

function Initialize-Native {
    if ('Fn8Auto.Native' -as [type]) { return }
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
namespace Fn8Auto {
    public static class Native {
        [StructLayout(LayoutKind.Sequential)]
        struct LASTINPUTINFO { public uint cbSize; public uint dwTime; }
        [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref LASTINPUTINFO info);
        [DllImport("kernel32.dll")] static extern uint GetTickCount();
        [DllImport("kernel32.dll")] static extern bool GetSystemTimes(out long idle, out long kernel, out long user);
        public static uint LastInputTick() {
            LASTINPUTINFO info = new LASTINPUTINFO();
            info.cbSize = (uint)Marshal.SizeOf(typeof(LASTINPUTINFO));
            GetLastInputInfo(ref info);
            return info.dwTime;
        }
        public static uint IdleMilliseconds() { return unchecked(GetTickCount() - LastInputTick()); }
        public static long[] SystemTimes() {
            long idle, kernel, user;
            GetSystemTimes(out idle, out kernel, out user);
            return new long[] { idle, kernel + user };
        }
    }
}
'@
}

# The owner came back: the script throws an OperationCanceledException.
function New-OwnerBack {
    param([string]$Message)
    return New-Object System.OperationCanceledException($Message)
}

function Assert-OwnerAway {
    if ([Fn8Auto.Native]::LastInputTick() -ne $script:BaselineInputTick) {
        throw (New-OwnerBack 'keyboard or mouse input arrived.')
    }
}

function Get-BuildProcesses {
    return @(Get-Process -Name 'cargo', 'rustc' -ErrorAction SilentlyContinue)
}

function Wait-ForIdle {
    # Returns $true when the PC is idle (input, builds, CPU load), $false at -MaxWaitHours.
    $deadline = (Get-Date).AddHours($MaxWaitHours)
    $needMs = [uint32]($WaitIdleMinutes * 60000)
    $lastNote = ''
    while ($true) {
        $idleMs = [Fn8Auto.Native]::IdleMilliseconds()
        $builds = Get-BuildProcesses
        $note = ''
        if ($idleMs -lt $needMs) {
            $note = "waiting for $WaitIdleMinutes min without input (idle now $([int]($idleMs / 1000)) s)"
        } elseif ($builds.Count -gt 0) {
            $note = "waiting: $($builds.Count) cargo/rustc process(es) run"
        } else {
            $tick = [Fn8Auto.Native]::LastInputTick()
            $t0 = [Fn8Auto.Native]::SystemTimes()
            $quiet = $true
            for ($i = 0; $i -lt $script:CpuWindowSeconds; $i++) {
                Start-Sleep -Seconds 1
                if ([Fn8Auto.Native]::LastInputTick() -ne $tick -or (Get-BuildProcesses).Count -gt 0) { $quiet = $false; break }
            }
            if ($quiet) {
                $t1 = [Fn8Auto.Native]::SystemTimes()
                $total = [double]($t1[1] - $t0[1])
                $busy = 0.0
                if ($total -gt 0) { $busy = 100.0 * ($total - [double]($t1[0] - $t0[0])) / $total }
                if ($busy -le $script:MaxCpuLoadPct) {
                    $script:BaselineInputTick = $tick
                    $script:IdleCpuPct = $busy
                    Write-Host ("Idle: no input for {0} min, no builds, CPU load {1}% over {2} s." -f $WaitIdleMinutes, (F $busy 1), $script:CpuWindowSeconds)
                    return $true
                }
                $note = ("waiting: CPU load {0}% over {1} s is above {2}%" -f (F $busy 1), $script:CpuWindowSeconds, (F $script:MaxCpuLoadPct 0))
            } else {
                $note = 'waiting: input or a build arrived during the CPU check'
            }
        }
        if ($note -ne $lastNote) {
            Write-Host ("[{0}] {1}" -f (Get-Date -Format 'HH:mm:ss'), $note)
            $lastNote = $note
        }
        if ((Get-Date) -gt $deadline) { return $false }
        Start-Sleep -Seconds 10
    }
}

# ---------------------------------------------------------------------------------------------
# Runs
# ---------------------------------------------------------------------------------------------

function Get-Binaries {
    $release = Join-Path $script:RepoRoot 'target\release'
    $fn8 = $(if ([string]::IsNullOrWhiteSpace($Fn8Exe)) { Join-Path $release 'fn8.exe' } else { $Fn8Exe })
    return [PSCustomObject]@{
        Bench = Join-Path $release 'fn8-bench.exe'
        Spike = Join-Path $release 'examples\spike.exe'
        Fn8   = $fn8
    }
}

# The config of fn8.exe in the leg C: the highlights on, with Kill on, so that the kill feed of
# the synthetic video gives an automatic save about each 12 s.
$script:Fn8Config = "[highlights]`nenabled = true`nkill = true`n"

function Get-Fn8Arguments {
    # The flags of fn8.exe in the leg C: the synthetic kill feed (no screen capture), no tray,
    # no pipe, no sound, no clipboard, no microphone, an own lock name, and its clips and
    # index in the folder of the step.
    param([string]$Folder, [int]$Seconds)
    return @('--synthetic', '--kill-feed', '--console', '--no-tray', '--no-ipc',
        '--pipe', "fn8-fps-ab-$PID", '--no-sound', '--no-clipboard', '--mic', 'off',
        '--normalize', 'off', '--run-for', [string]$Seconds,
        '--out-dir', (Join-Path $Folder 'clips'), '--library-db', (Join-Path $Folder 'library.db'))
}

function Write-Json {
    param($Value, [string]$Path)
    ConvertTo-Json -InputObject $Value -Depth 8 | Set-Content -LiteralPath $Path -Encoding UTF8
}

function Start-Hidden {
    # Starts a console program in this console (no new window) with redirected output.
    param([string]$FilePath, [string[]]$Arguments, [string]$LogBase)
    $quoted = @($Arguments | ForEach-Object { if ($_ -match '[\s"]') { '"' + ($_ -replace '"', '\"') + '"' } else { $_ } })
    $p = Start-Process -FilePath $FilePath -ArgumentList $quoted -NoNewWindow -PassThru `
        -RedirectStandardOutput "$LogBase.out.txt" -RedirectStandardError "$LogBase.err.txt"
    $null = $p.Handle  # keeps the exit code readable in Windows PowerShell 5.1
    return $p
}

function Show-LogTail {
    param([string]$LogBase)
    foreach ($suffix in @('out', 'err')) {
        $path = "$LogBase.$suffix.txt"
        if (Test-Path -LiteralPath $path) {
            Get-Content -LiteralPath $path -Tail 15 | ForEach-Object { Write-Host "    $_" }
        }
    }
}

function Stop-Started {
    # Ends a process that this script started, if it still runs.
    param($Process)
    if ($null -ne $Process -and -not $Process.HasExited) {
        Stop-Process -Id $Process.Id -Force -ErrorAction SilentlyContinue
        $null = $Process.WaitForExit(5000)
    }
}

function Read-Sample {
    param($Process, [hashtable]$State, [string]$Phase, [int]$Cores)
    $now = Get-Date
    $running = -not $Process.HasExited
    $cpuPct = 0.0
    $wsMB = 0.0
    if ($running) {
        try {
            $Process.Refresh()
            $cpu = $Process.TotalProcessorTime.TotalSeconds
            $wsMB = [double]$Process.WorkingSet64 / 1000000.0
            if ($null -ne $State.LastTime) {
                $wall = ($now - $State.LastTime).TotalSeconds
                if ($wall -gt 0) { $cpuPct = 100.0 * ($cpu - $State.LastCpu) / ($wall * $Cores) }
            } else {
                $running = $false  # the first sample has no CPU interval
            }
            $State.LastTime = $now
            $State.LastCpu = $cpu
        } catch {
            $running = $false
        }
    }
    return [ordered]@{
        t       = [Math]::Round(($now - $State.Start).TotalSeconds, 2)
        phase   = $Phase
        running = $running
        cpu_pct = [Math]::Round($cpuPct, 4)
        ws_mb   = [Math]::Round($wsMB, 3)
    }
}

function Invoke-Step {
    # One bench run, with the spike when -WithSpike, or with fn8.exe and the highlights when
    # -WithFn8 (leg C). Returns the bench exit code.
    param(
        [string]$Name,
        [string[]]$BenchArgs,
        [int]$BenchSeconds,
        [switch]$WithSpike,
        [switch]$WithFn8
    )
    Assert-OwnerAway
    $bin = Get-Binaries
    $benchJson = Join-Path $script:OutDir "$Name.bench.json"
    $framesJson = Join-Path $script:OutDir "$Name.frames.json"
    $allBenchArgs = @($BenchArgs) + @('--out', $benchJson, '--frame-times', $framesJson)
    $spike = $null
    $recorderName = $(if ($WithFn8) { 'fn8' } else { 'spike' })
    $samples = New-Object 'System.Collections.Generic.List[object]'
    $sampleState = @{ Start = Get-Date; LastTime = $null; LastCpu = 0.0 }
    $cores = [Environment]::ProcessorCount
    $mp4 = Join-Path $script:TempDir "$Name.mp4"

    Write-Host ("[{0}] {1}: fn8-bench {2}{3}" -f (Get-Date -Format 'HH:mm:ss'), $Name, ($BenchArgs -join ' '), $(if ($WithSpike) { ' + spike' } elseif ($WithFn8) { ' + fn8 --kill-feed (highlights on)' } else { '' }))
    try {
        $recorderSeconds = $script:SpikeLeadSeconds + $script:BenchStartSeconds + $BenchSeconds + $script:SpikeTailSeconds
        if ($WithSpike) {
            $env:FN8_ALLOW_LIVE_CAPTURE = '1'
            try {
                $spike = Start-Hidden -FilePath $bin.Spike -LogBase (Join-Path $script:TempDir "$Name.spike") -Arguments @(
                    '--seconds', [string]$recorderSeconds, '--out', $mp4, '--stats-json', (Join-Path $script:OutDir "$Name.spike.json"))
            } finally {
                Remove-Item Env:\FN8_ALLOW_LIVE_CAPTURE -ErrorAction SilentlyContinue
            }
        } elseif ($WithFn8) {
            # Its own APPDATA with the config of the leg: the settings of the owner stay as
            # they are. Its clips go to the temp folder, which the script deletes.
            $fn8Dir = Join-Path $script:TempDir "$Name.fn8-run"
            $appData = Join-Path $fn8Dir 'appdata'
            New-Item -ItemType Directory -Path (Join-Path $appData 'fn8') -Force | Out-Null
            Set-Content -LiteralPath (Join-Path $appData 'fn8\config.toml') -Value $script:Fn8Config -Encoding ASCII -NoNewline
            $savedAppData = $env:APPDATA
            $env:APPDATA = $appData
            try {
                $spike = Start-Hidden -FilePath $bin.Fn8 -LogBase (Join-Path $script:TempDir "$Name.fn8") -Arguments (Get-Fn8Arguments -Folder $fn8Dir -Seconds $recorderSeconds)
            } finally {
                $env:APPDATA = $savedAppData
            }
        }
        if ($null -ne $spike) {
            $leadEnd = (Get-Date).AddSeconds($script:SpikeLeadSeconds)
            $null = Read-Sample -Process $spike -State $sampleState -Phase 'lead' -Cores $cores
            while ((Get-Date) -lt $leadEnd) {
                Start-Sleep -Seconds 1
                $samples.Add((Read-Sample -Process $spike -State $sampleState -Phase 'lead' -Cores $cores))
                Assert-OwnerAway
                if ($spike.HasExited) { throw "The $recorderName stopped before the bench started (exit $($spike.ExitCode))." }
            }
        }

        $bench = Start-Hidden -FilePath $bin.Bench -Arguments $allBenchArgs -LogBase (Join-Path $script:TempDir "$Name.bench")
        $benchDeadline = (Get-Date).AddSeconds($BenchSeconds + 30)
        while (-not $bench.WaitForExit(1000)) {
            if ($null -ne $spike) { $samples.Add((Read-Sample -Process $spike -State $sampleState -Phase 'bench' -Cores $cores)) }
            if ((Get-Date) -gt $benchDeadline) {
                Stop-Started $bench
                throw "fn8-bench did not end within $($BenchSeconds + 30) s."
            }
        }
        $code = $bench.ExitCode
        if ($code -ne 0 -and $code -ne 3) {
            Write-Host "  fn8-bench exit code $code. Log tail:" -ForegroundColor Red
            Show-LogTail -LogBase (Join-Path $script:TempDir "$Name.bench")
        }

        if ($null -ne $spike) {
            if ($code -eq 3) {
                Stop-Started $spike
            } else {
                $spikeDeadline = (Get-Date).AddSeconds($script:SpikeTailSeconds + $script:BenchStartSeconds + 60)
                while (-not $spike.WaitForExit(1000)) {
                    $samples.Add((Read-Sample -Process $spike -State $sampleState -Phase 'tail' -Cores $cores))
                    if ((Get-Date) -gt $spikeDeadline) {
                        Stop-Started $spike
                        throw "The $recorderName did not end in time."
                    }
                }
                if ($spike.ExitCode -ne 0) {
                    Write-Host "  $recorderName exit code $($spike.ExitCode). Log tail:" -ForegroundColor Red
                    Show-LogTail -LogBase (Join-Path $script:TempDir "$Name.$recorderName")
                    throw "The $recorderName failed in $Name."
                }
                if ($WithFn8) {
                    # The automatic saves of the leg: the lines of fn8.exe.
                    $out = Join-Path $script:TempDir "$Name.fn8.out.txt"
                    $saves = @(Select-String -LiteralPath $out -SimpleMatch 'Highlight saved:' -ErrorAction SilentlyContinue).Count
                    Write-Json -Value ([ordered]@{ highlight_saves = $saves }) -Path (Join-Path $script:OutDir "$Name.fn8.json")
                    Write-Host "  fn8: $saves automatic saves."
                }
            }
            # ToArray, not @(): @() on a list of ordered dictionaries fails in PowerShell 5.1.
            Write-Json -Value $samples.ToArray() -Path (Join-Path $script:OutDir "$Name.samples.json")
        }
        return $code
    } finally {
        Stop-Started $spike
        foreach ($f in @($mp4, "$mp4.part")) {
            if (Test-Path -LiteralPath $f) { Remove-Item -LiteralPath $f -Force }
        }
    }
}

function Test-StepCode {
    param([int]$Code, [string]$Name)
    if ($Code -eq 3) { throw (New-OwnerBack "fn8-bench stopped in $Name (owner input, lock or display off).") }
    if ($Code -ne 0) { throw "fn8-bench failed in $Name (exit $Code)." }
}

function Invoke-DisplayCheck {
    # After an exclusive run: reset the display if a mode change stayed behind.
    $bin = Get-Binaries
    $text = & $bin.Bench --restore-display 2>&1 | Out-String
    $check = $null
    try { $check = $text | ConvertFrom-Json } catch { $check = [PSCustomObject]@{ error = $text.Trim() } }
    return $check
}

function Get-JsonFile {
    param([string]$Path)
    if (Test-Path -LiteralPath $Path -PathType Leaf) {
        return Get-Content -LiteralPath $Path -Raw | ConvertFrom-Json
    }
    return $null
}

function Write-Summary {
    param($Compare, [string]$Status, [string]$Note, $Meta, $Exclusive)
    $md = New-Object 'System.Collections.Generic.List[string]'
    $md.Add('# fn8 automatic FPS A/B test')
    $md.Add('')
    $md.Add("Folder: ``$($script:OutDir)``. Started: $($Meta.started). Ended: $((Get-Date).ToString('yyyy-MM-dd HH:mm:ss')).")
    $md.Add('')
    $md.Add('## Result')
    $md.Add('')
    $md.Add("- Status: **$Status**.")
    if ($Note) { $md.Add("- Note: $Note") }
    $gateText = switch ($Compare.GateValid) { $true { 'yes' } $false { 'no: NVIDIA Instant Replay was on, so the A runs are not "recorder off"' } default { 'unknown: the Instant Replay state could not be read' } }
    $md.Add("- Valid for Gate 1: $gateText.")
    foreach ($d in $Compare.Details) { $md.Add("- Failed: $d") }
    $md.Add('')
    $md.Add('## Heavy load (GPU-limited): limits')
    $md.Add('')
    $md.Add('| Check | Limit | Value | Result |')
    $md.Add('|---|---|---|---|')
    $h = $Compare.Loads['heavy']
    $row = {
        param($name, $limit, $value, $unit)
        if ($null -eq $value) { return "| $name | $(F $limit 1)$unit | no data | FAIL |" }
        $ok = $(if ($value -le $limit) { 'pass' } else { 'FAIL' })
        return "| $name | $(F $limit 1)$unit or less | $(F $value 2)$unit | $ok |"
    }
    $md.Add((& $row 'FPS cost (A to B)' $script:LimitFpsCostPct $h.FpsCostPct '%'))
    $md.Add((& $row '1% low cost' $script:LimitLow1CostPct $h.Low1CostPct '%'))
    $cpu = $null; $ws = $null
    if ($null -ne $h.Spike) { $cpu = $h.Spike.MeanCpuPct; $ws = $h.Spike.MaxWorkingSetMB }
    $md.Add((& $row 'Spike CPU, mean, % of all cores' $script:LimitSpikeCpuPct $cpu '%'))
    $md.Add((& $row 'Spike working set, peak' $script:LimitSpikeMemMB $ws ' MB'))
    $md.Add('')
    $md.Add('## Frame rates per load')
    $md.Add('')
    $md.Add('| Load | Side | Frames | Average FPS | 1% low FPS |')
    $md.Add('|---|---|---|---|---|')
    foreach ($load in @('heavy', 'light')) {
        $e = $Compare.Loads[$load]
        foreach ($side in @('A', 'B', 'C')) {
            $s = $e.$side
            if ($null -ne $s) { $md.Add("| $load | $side | $($s.Total.Frames) | $(F $s.Total.AvgFps) | $(F $s.Total.Low1Fps) |") }
        }
    }
    $md.Add('')
    $l = $Compare.Loads['light']
    if ($null -ne $l.FpsCostPct) {
        $lineLight = "Light load (CPU-limited, no limit): FPS cost $(F $l.FpsCostPct)%, 1% low cost $(F $l.Low1CostPct)%"
        if ($null -ne $l.Spike) { $lineLight += ", spike CPU $(F $l.Spike.MeanCpuPct)%, working set peak $(F $l.Spike.MaxWorkingSetMB 1) MB" }
        $md.Add("$lineLight.")
        $md.Add('')
    }
    $withC = @('heavy', 'light') | Where-Object { $null -ne $Compare.Loads[$_].C }
    if (@($withC).Count -gt 0) {
        $md.Add('## Leg C: fn8 with the highlights (no limit)')
        $md.Add('')
        $md.Add('fn8.exe records the synthetic kill feed (`--synthetic --kill-feed`, no screen capture) with `highlights.enabled` and Kill on: the region tap, the detector and an automatic save about each 12 s.')
        $md.Add('')
        $md.Add('| Load | FPS cost (A to C) | 1% low cost | fn8 CPU, mean, % of all cores | fn8 working set, peak | Automatic saves |')
        $md.Add('|---|---|---|---|---|---|')
        foreach ($load in $withC) {
            $e = $Compare.Loads[$load]
            $cCpu = $(if ($null -ne $e.Fn8) { (F $e.Fn8.MeanCpuPct) + '%' } else { 'no data' })
            $cWs = $(if ($null -ne $e.Fn8) { (F $e.Fn8.MaxWorkingSetMB 1) + ' MB' } else { 'no data' })
            $cCost = $(if ($null -ne $e.CFpsCostPct) { (F $e.CFpsCostPct) + '%' } else { 'no data' })
            $cLow = $(if ($null -ne $e.CLow1CostPct) { (F $e.CLow1CostPct) + '%' } else { 'no data' })
            $md.Add("| $load | $cCost | $cLow | $cCpu | $cWs | $($e.CSaves) |")
        }
        $md.Add('')
    }
    $md.Add('## Rounds')
    $md.Add('')
    $md.Add('| Run | Frames | Average FPS | 1% low FPS |')
    $md.Add('|---|---|---|---|')
    foreach ($load in @('heavy', 'light')) {
        foreach ($side in @('A', 'B', 'C')) {
            $s = $Compare.Loads[$load].$side
            if ($null -eq $s) { continue }
            foreach ($r in $s.Rounds) { $md.Add("| $($r.File -replace '\.frames\.json$', '') | $($r.Frames) | $(F $r.AvgFps) | $(F $r.Low1Fps) |") }
        }
    }
    $md.Add('')
    foreach ($load in @('heavy', 'light')) {
        $ci = $Compare.Loads[$load].Ci
        if ($null -eq $ci) { continue }
        $perRound = ($ci.CostsPct | ForEach-Object { (F $_) + '%' }) -join ', '
        $md.Add(("Paired round costs, {0}: {1}. Mean {2}%, 95% interval {3}% to {4}%." -f $load, $perRound, (F $ci.MeanPct), (F $ci.LowerPct), (F $ci.UpperPct)))
        $md.Add('')
    }
    $md.Add('## Exclusive fullscreen with the spike (no limit)')
    $md.Add('')
    $md.Add('| Run | Bench FPS | Fullscreen kept | Captured | Encoded | Repeated | Frame pool recreations | Display reset after |')
    $md.Add('|---|---|---|---|---|---|---|---|')
    foreach ($x in $Exclusive) {
        $md.Add("| $($x.name) | $($x.fps) | $($x.fullscreen_kept) | $($x.captured) | $($x.encoded) | $($x.repeated) | $($x.recreations) | $($x.display_reset) |")
    }
    $md.Add('')
    $md.Add('A frozen capture (OBS issue 14021) shows as few captured frames. The 1920x1080 run must show 1 or more frame pool recreations.')
    $md.Add('')
    $md.Add('## Setup')
    $md.Add('')
    $md.Add("1. Heavy loop count: $($Meta.loops) (calibrated once for $($Meta.target_fps) FPS).")
    $md.Add("2. Rounds: $($Meta.rounds) of $($Meta.seconds) s after $($Meta.warmup) s warmup, order A B C A B C per load.")
    $md.Add("3. NVIDIA Instant Replay: $($Meta.instant_replay.state).")
    foreach ($ev in $Meta.instant_replay.evidence) { $md.Add("   - $ev") }
    $md.Add("4. CPU load before the start: $(F $Meta.idle_cpu_pct 1)% over $($script:CpuWindowSeconds) s.")
    $md | Set-Content -LiteralPath (Join-Path $script:OutDir 'summary.md') -Encoding UTF8
}

function Invoke-RunMode {
    $bin = Get-Binaries
    $stamp = Get-Date -Format 'yyyy-MM-dd_HHmmss'
    if ([string]::IsNullOrWhiteSpace($Out)) {
        $outDir = Join-Path $script:RepoRoot "scratch\auto-perf\$stamp"
    } elseif ([System.IO.Path]::IsPathRooted($Out)) {
        $outDir = $Out
    } else {
        $outDir = Join-Path (Get-Location).Path $Out
    }
    $missing = @($bin.Bench, $bin.Spike, $bin.Fn8 | Where-Object { -not (Test-Path -LiteralPath $_ -PathType Leaf) })
    $abSeconds = $Warmup + $Seconds
    $calibrated = '<loops from calibration>'
    $heavyArgs = "--present borderless --load heavy --loops $calibrated --warmup $Warmup --seconds $Seconds"
    $lightArgs = "--present borderless --load light --warmup $Warmup --seconds $Seconds"
    $ir = Get-InstantReplayState

    if ($WhatIfPreference) {
        Write-Host '--- auto-fps-ab.ps1 plan (WhatIf) ---'
        Write-Host "fn8-bench:   $($bin.Bench) $(if (Test-Path -LiteralPath $bin.Bench) { '(found)' } else { '(MISSING)' })"
        Write-Host "spike:       $($bin.Spike) $(if (Test-Path -LiteralPath $bin.Spike) { '(found)' } else { '(MISSING)' })"
        Write-Host "fn8:         $($bin.Fn8) $(if (Test-Path -LiteralPath $bin.Fn8) { '(found)' } else { '(MISSING)' })"
        Write-Host "Output:      $outDir"
        Write-Host "Wait:        $WaitIdleMinutes min without input, no cargo/rustc, CPU <= $(F $script:MaxCpuLoadPct 0)% over $($script:CpuWindowSeconds) s; give up after $MaxWaitHours h"
        Write-Host "Instant Replay: $($ir.state)"
        foreach ($ev in $ir.evidence) { Write-Host "  - $ev" }
        Write-Host '1. calibration: fn8-bench --present borderless --load heavy --warmup 1 --seconds 5'
        $n = 2
        foreach ($load in @('heavy', 'light')) {
            $stepArgs = $(if ($load -eq 'heavy') { $heavyArgs } else { $lightArgs })
            for ($r = 1; $r -le $Rounds; $r++) {
                Write-Host "$n. $load-A-${r}: fn8-bench $stepArgs"; $n++
                Write-Host "$n. $load-B-${r}: spike --seconds $($script:SpikeLeadSeconds + $script:BenchStartSeconds + $abSeconds + $script:SpikeTailSeconds) (FN8_ALLOW_LIVE_CAPTURE=1), then $($script:SpikeLeadSeconds) s later fn8-bench $stepArgs"; $n++
                $fn8Args = (Get-Fn8Arguments -Folder '<temp>' -Seconds ($script:SpikeLeadSeconds + $script:BenchStartSeconds + $abSeconds + $script:SpikeTailSeconds)) -join ' '
                Write-Host "$n. $load-C-${r}: fn8 $fn8Args (APPDATA=<temp>, config: highlights.enabled, kill), then $($script:SpikeLeadSeconds) s later fn8-bench $stepArgs"; $n++
            }
        }
        Write-Host "$n. exclusive-native: spike + fn8-bench --present exclusive --load heavy --loops $calibrated --warmup $($script:ExclusiveWarmup) --seconds $($script:ExclusiveSeconds); then fn8-bench --restore-display"; $n++
        Write-Host "$n. exclusive-1080p: the same with --resolution 1920x1080; then fn8-bench --restore-display"
        Write-Host 'Then: delete every MP4, compare, write summary.md.'
        Write-Host 'No processes started and no files written (-WhatIf).'
        return 0
    }

    if ($missing.Count -gt 0) {
        Write-Host 'Missing release binaries:' -ForegroundColor Red
        foreach ($m in $missing) { Write-Host "  $m" }
        Write-Host 'Build them first (this script builds nothing):'
        Write-Host '  cargo build --release -p fn8-bench'
        Write-Host '  cargo build --release -p fn8-encode --example spike'
        Write-Host '  cargo build --release -p fn8 (or give -Fn8Exe <packaged fn8.exe>)'
        return 2
    }

    Initialize-Native
    Write-Host "Instant Replay: $($ir.state)"
    if (-not (Wait-ForIdle)) {
        Write-Host "The PC was not idle within $MaxWaitHours h. Nothing ran." -ForegroundColor Yellow
        return 2
    }

    $script:OutDir = $outDir
    $script:TempDir = Join-Path ([System.IO.Path]::GetTempPath()) "fn8-auto-perf-$stamp"
    New-Item -ItemType Directory -Path $script:OutDir -Force | Out-Null
    New-Item -ItemType Directory -Path $script:TempDir -Force | Out-Null
    $savedPath = $env:PATH
    # The spike needs the FFmpeg DLLs. This changes PATH for this process and its children only.
    $env:PATH = "$($script:FfmpegBin);$env:PATH"

    $meta = [ordered]@{
        started        = (Get-Date).ToString('yyyy-MM-dd HH:mm:ss')
        computer       = $env:COMPUTERNAME
        rounds         = $Rounds
        seconds        = $Seconds
        warmup         = $Warmup
        target_fps     = 144
        loops          = $null
        idle_cpu_pct   = $script:IdleCpuPct
        instant_replay = $ir
        limits         = [ordered]@{ fps_cost_pct = $script:LimitFpsCostPct; low1_cost_pct = $script:LimitLow1CostPct; spike_cpu_pct = $script:LimitSpikeCpuPct; spike_ws_mb = $script:LimitSpikeMemMB }
    }
    $exclusive = New-Object 'System.Collections.Generic.List[object]'
    $status = 'ERROR'
    $note = ''
    $exitCode = 1
    try {
        Write-Json -Value $meta -Path (Join-Path $script:OutDir 'meta.json')
        $code = Invoke-Step -Name 'calibration' -BenchSeconds (3 + 1 + 5) -BenchArgs @('--present', 'borderless', '--load', 'heavy', '--warmup', '1', '--seconds', '5')
        Test-StepCode -Code $code -Name 'calibration'
        $cal = Get-JsonFile (Join-Path $script:OutDir 'calibration.bench.json')
        $loops = [int]$cal.loops
        $meta.loops = $loops
        Write-Json -Value $meta -Path (Join-Path $script:OutDir 'meta.json')
        Write-Host "Heavy loop count: $loops"
        Remove-Item -LiteralPath (Join-Path $script:OutDir 'calibration.frames.json') -ErrorAction SilentlyContinue

        foreach ($load in @('heavy', 'light')) {
            $benchArgs = @('--present', 'borderless', '--load', $load, '--warmup', [string]$Warmup, '--seconds', [string]$Seconds)
            if ($load -eq 'heavy') { $benchArgs += @('--loops', [string]$loops) }
            for ($r = 1; $r -le $Rounds; $r++) {
                foreach ($side in @('A', 'B', 'C')) {
                    Start-Sleep -Seconds $script:PauseSeconds
                    $name = "$load-$side-$r"
                    $code = Invoke-Step -Name $name -BenchArgs $benchArgs -BenchSeconds $abSeconds -WithSpike:($side -eq 'B') -WithFn8:($side -eq 'C')
                    Test-StepCode -Code $code -Name $name
                }
            }
        }

        foreach ($x in @(@{ Name = 'exclusive-native'; Extra = @() }, @{ Name = 'exclusive-1080p'; Extra = @('--resolution', '1920x1080') })) {
            Start-Sleep -Seconds $script:PauseSeconds
            $benchArgs = @('--present', 'exclusive', '--load', 'heavy', '--loops', [string]$loops, '--warmup', [string]$script:ExclusiveWarmup, '--seconds', [string]$script:ExclusiveSeconds) + $x.Extra
            $code = -1
            $err = ''
            try {
                $code = Invoke-Step -Name $x.Name -BenchArgs $benchArgs -BenchSeconds ($script:ExclusiveWarmup + $script:ExclusiveSeconds) -WithSpike
            } catch [System.OperationCanceledException] {
                throw
            } catch {
                $err = $_.Exception.Message
            } finally {
                $check = Invoke-DisplayCheck
                Write-Json -Value $check -Path (Join-Path $script:OutDir "$($x.Name).display.json")
            }
            if ($code -eq 3) { Test-StepCode -Code $code -Name $x.Name }
            $b = Get-JsonFile (Join-Path $script:OutDir "$($x.Name).bench.json")
            $s = Get-JsonFile (Join-Path $script:OutDir "$($x.Name).spike.json")
            $fps = 'error'
            if ($null -ne $b -and $null -ne $b.stats) { $fps = F ([double]$b.stats.avg_fps) }
            if ($err) { $fps = "error: $err" } elseif ($code -ne 0) { $fps = "error: exit $code" }
            $exclusive.Add([PSCustomObject]@{
                    name            = $x.Name
                    fps             = $fps
                    fullscreen_kept = $(if ($null -ne $b) { $b.fullscreen_kept } else { '' })
                    captured        = $(if ($null -ne $s) { $s.frames_captured } else { '' })
                    encoded         = $(if ($null -ne $s) { $s.frames_encoded } else { '' })
                    repeated        = $(if ($null -ne $s) { $s.frames_repeated } else { '' })
                    recreations     = $(if ($null -ne $s) { $s.frame_pool_recreations } else { '' })
                    display_reset   = $(if ($null -ne (Get-JsonProperty $check 'reset')) { $check.reset } else { 'check failed' })
                })
        }

        $compare = Invoke-AbCompare -Folder $script:OutDir
        foreach ($line in (Format-Compare -Result $compare)) { Write-Host $line }
        if ($compare.Passed) {
            $status = 'PASS'
            $exitCode = 0
        } else {
            $status = 'FAIL'
            $exitCode = 1
        }
        if ($compare.GateValid -ne $true) { $note = 'The result does not count for Gate 1 (see "Valid for Gate 1").' }
        Write-Summary -Compare $compare -Status $status -Note $note -Meta $meta -Exclusive $exclusive
        Write-Json -Value ([ordered]@{ status = $status; reasons = $compare.Reasons; details = $compare.Details; instant_replay = $compare.InstantReplay; gate_valid = $compare.GateValid; exclusive = $exclusive.ToArray() }) -Path (Join-Path $script:OutDir 'result.json')
    } catch [System.OperationCanceledException] {
        $status = 'INTERRUPTED'
        $note = "The owner came back: $($_.Exception.Message) The run stopped."
        $exitCode = 3
        Write-Host $note -ForegroundColor Yellow
        $compare = Invoke-AbCompare -Folder $script:OutDir
        Write-Summary -Compare $compare -Status $status -Note $note -Meta $meta -Exclusive $exclusive
        Write-Json -Value ([ordered]@{ status = $status; note = $note }) -Path (Join-Path $script:OutDir 'result.json')
    } catch {
        $status = 'ERROR'
        $note = $_.Exception.Message
        $exitCode = 1
        Write-Host "ERROR: $note" -ForegroundColor Red
        Write-Json -Value ([ordered]@{ status = $status; note = $note }) -Path (Join-Path $script:OutDir 'result.json')
    } finally {
        $env:PATH = $savedPath
        Get-ChildItem -LiteralPath $script:OutDir -Filter '*.mp4*' -File -ErrorAction SilentlyContinue | Remove-Item -Force
        Remove-Item -LiteralPath $script:TempDir -Recurse -Force -ErrorAction SilentlyContinue
    }
    Write-Host "Result: $status. Files: $($script:OutDir)"
    return $exitCode
}

# ---------------------------------------------------------------------------------------------
# Entry point
# ---------------------------------------------------------------------------------------------
switch ($PSCmdlet.ParameterSetName) {
    'SelfTest' { Invoke-SelfTestMode }
    'Run' { exit (Invoke-RunMode) }
    default { throw "Unknown parameter set: $($PSCmdlet.ParameterSetName)" }
}
