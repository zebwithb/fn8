<#
.SYNOPSIS
  Measures game FPS cost and recorder resource usage for fn8 using PresentMon.

.DESCRIPTION
  Supports three modes:
    1. Record mode (-Label off|shadowplay|fn8 -Process <game.exe>):
       Waits for the target game process (never starts a game), runs PresentMon
       for the requested number of runs, and samples recorder CPU, working set,
       and UI processes once per second.
    2. Compare mode (-Compare <folder>):
       Computes average FPS, 1% low FPS, FPS cost vs 'off', recorder CPU %,
       recorder peak working set (MB), and UI process presence. Exits 1 if any
       PLAN.md section 7 limit is exceeded.
    3. Self-test mode (-SelfTest):
       Runs the compare logic against scripts/perf-fixtures/ (one passing set
       and failing sets for every limit) and exits 1 if any result is wrong.

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts/perf-ab.ps1 -SelfTest

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts/perf-ab.ps1 -Label fn8 -Process game.exe -Recorder fn8.exe -Seconds 60 -Runs 3 -Out scratch\perf\2026-12-04

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts/perf-ab.ps1 -Compare scratch\perf\2026-12-04
#>
[CmdletBinding(SupportsShouldProcess = $true, DefaultParameterSetName = 'Record')]
param(
    [Parameter(Mandatory = $true, ParameterSetName = 'Record')]
    [ValidateSet('off', 'shadowplay', 'fn8')]
    [string]$Label,

    [Parameter(Mandatory = $true, ParameterSetName = 'Record')]
    [ValidateNotNullOrEmpty()]
    [string]$Process,

    [Parameter(ParameterSetName = 'Record')]
    [ValidateNotNullOrEmpty()]
    [string]$Recorder = 'fn8.exe',

    [Parameter(ParameterSetName = 'Record')]
    [ValidateRange(1, 3600)]
    [int]$Seconds = 60,

    [Parameter(ParameterSetName = 'Record')]
    [ValidateRange(1, 20)]
    [int]$Runs = 3,

    [Parameter(ParameterSetName = 'Record')]
    [string]$Out = '',

    [Parameter(Mandatory = $true, ParameterSetName = 'Compare')]
    [ValidateNotNullOrEmpty()]
    [string]$Compare,

    [Parameter(Mandatory = $true, ParameterSetName = 'SelfTest')]
    [switch]$SelfTest
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

# ---------------------------------------------------------------------------------------------
# Pinned PresentMon release (GameTechDev/PresentMon on GitHub)
# ---------------------------------------------------------------------------------------------
$script:PresentMonVersion = 'v2.6.0'
$script:PresentMonExeName = 'PresentMon-2.6.0-x64.exe'
$script:PresentMonUrl     = 'https://github.com/GameTechDev/PresentMon/releases/download/v2.6.0/PresentMon-2.6.0-x64.exe'
$script:PresentMonSha256  = 'b2a706bc6ad475749e3b7e3409263aa1e6906d45bdcf993f6dbc0f660188f1af'

# PLAN.md section 7 acceptance limits
$script:LimitShadowPlayDeltaPct = 1.0
$script:LimitFpsCostPct         = 3.0
$script:LimitLow1CostPct        = 5.0
$script:LimitRecorderCpuPct     = 1.0
$script:LimitRecorderMemMB      = 150.0

$script:RepoRoot = Split-Path -Parent $PSScriptRoot

function Normalize-ProcessBaseName {
    param([Parameter(Mandatory = $true)][string]$Name)
    $trimmed = $Name.Trim()
    if ([string]::IsNullOrWhiteSpace($trimmed)) {
        throw 'Process name cannot be empty.'
    }
    if ($trimmed -match '[\\/]') {
        throw "Process name '$Name' must be an executable name, not a path."
    }
    if ($trimmed.ToLowerInvariant().EndsWith('.exe')) {
        return $trimmed.Substring(0, $trimmed.Length - 4)
    }
    return $trimmed
}

function Resolve-UserPath {
    param([Parameter(Mandatory = $true)][string]$PathValue)
    if ([System.IO.Path]::IsPathRooted($PathValue)) {
        return [System.IO.Path]::GetFullPath($PathValue)
    }
    return [System.IO.Path]::GetFullPath((Join-Path (Get-Location).Path $PathValue))
}

function Get-Sha256Lower {
    param([Parameter(Mandatory = $true)][string]$Path)
    return (Get-FileHash -Algorithm SHA256 -LiteralPath $Path).Hash.ToLowerInvariant()
}

function Test-PresentMonPermission {
    $identity  = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = New-Object Security.Principal.WindowsPrincipal($identity)
    if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        return $true
    }
    # Well-known SID for Builtin\Performance Log Users (works on all Windows UI languages)
    $perfLogSid = 'S-1-5-32-559'
    foreach ($group in $identity.Groups) {
        if ($group.Value -eq $perfLogSid) {
            return $true
        }
    }
    return $false
}

function Assert-PresentMonPermission {
    if (Test-PresentMonPermission) {
        return
    }
    $groupName = 'Performance Log Users'
    try {
        $sidObj = New-Object System.Security.Principal.SecurityIdentifier('S-1-5-32-559')
        $ntAccount = $sidObj.Translate([System.Security.Principal.NTAccount])
        if ($ntAccount.Value -match '\\(.+)$') {
            $groupName = $Matches[1]
        }
    } catch {
        # Keep default English group name if translation fails.
    }
    Write-Host ''
    Write-Host 'ERROR: PresentMon requires Administrator rights or the Performance Log Users group.' -ForegroundColor Red
    Write-Host 'Fix (run once, no need to run games as admin):'
    Write-Host '  1. Open PowerShell as Administrator.'
    Write-Host "  2. Run: net localgroup `"$groupName`" `"$env:USERNAME`" /add"
    Write-Host '  3. Sign out of Windows and sign back in so the group takes effect.'
    Write-Host '  4. Run this script again in a normal PowerShell window.'
    Write-Host ''
    exit 1
}

function Get-PresentMonPath {
    $dir = Join-Path (Join-Path $env:LOCALAPPDATA 'fn8-dev') 'presentmon'
    return (Join-Path $dir $script:PresentMonExeName)
}

function Install-PresentMon {
    $dest = Get-PresentMonPath
    $dir  = Split-Path -Parent $dest
    if (Test-Path -LiteralPath $dest -PathType Leaf) {
        $existingHash = Get-Sha256Lower -Path $dest
        if ($existingHash -eq $script:PresentMonSha256) {
            return $dest
        }
        Write-Host "Existing PresentMon SHA-256 mismatch ($existingHash). Re-downloading..."
        Remove-Item -LiteralPath $dest -Force
    }
    if (-not (Test-Path -LiteralPath $dir)) {
        New-Item -ItemType Directory -Path $dir -Force | Out-Null
    }
    $part = "$dest.$PID.part"
    if (Test-Path -LiteralPath $part) {
        Remove-Item -LiteralPath $part -Force
    }
    Write-Host "Downloading PresentMon $($script:PresentMonVersion) from $($script:PresentMonUrl)"
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    Invoke-WebRequest -UseBasicParsing -Uri $script:PresentMonUrl -OutFile $part
    $actual = Get-Sha256Lower -Path $part
    if ($actual -ne $script:PresentMonSha256) {
        Remove-Item -LiteralPath $part -Force
        throw "SHA-256 mismatch for $($script:PresentMonUrl)`n  expected $($script:PresentMonSha256)`n  actual   $actual"
    }
    Move-Item -LiteralPath $part -Destination $dest -Force
    Write-Host "Verified PresentMon ($dest)"
    return $dest
}

function Get-WebView2ChildState {
    param(
        [int[]]$RecorderPids,
        [int[]]$UiPids
    )
    $rootPids = @()
    if ($RecorderPids) { $rootPids += $RecorderPids }
    if ($UiPids)       { $rootPids += $UiPids }
    if ($rootPids.Count -eq 0) {
        return $false
    }
    $wvProcs = @(Get-CimInstance -ClassName Win32_Process -Filter "Name = 'msedgewebview2.exe'" -ErrorAction SilentlyContinue | Where-Object { $null -ne $_ })
    if ($wvProcs.Count -eq 0) {
        return $false
    }
    $ownedPids = New-Object 'System.Collections.Generic.HashSet[int]'
    foreach ($p in $rootPids) {
        [void]$ownedPids.Add([int]$p)
    }
    $changed = $true
    while ($changed) {
        $changed = $false
        foreach ($proc in $wvProcs) {
            $pidVal  = [int]$proc.ProcessId
            $ppidVal = [int]$proc.ParentProcessId
            if ($ownedPids.Contains($ppidVal) -and (-not $ownedPids.Contains($pidVal))) {
                [void]$ownedPids.Add($pidVal)
                $changed = $true
            }
        }
    }
    foreach ($proc in $wvProcs) {
        if ($ownedPids.Contains([int]$proc.ProcessId)) {
            return $true
        }
    }
    return $false
}

function Read-RecorderSampleState {
    param(
        [string]$RecorderBaseName,
        [hashtable]$PrevCpuByPid,
        [datetime]$NowUtc,
        [double]$ElapsedSeconds,
        [int]$LogicalCores
    )
    $recProcs = @(Get-Process -Name $RecorderBaseName -ErrorAction SilentlyContinue | Where-Object { $null -ne $_ })
    $uiProcs  = @(Get-Process -Name 'fn8-ui' -ErrorAction SilentlyContinue | Where-Object { $null -ne $_ })

    $recRunning = ($recProcs.Count -gt 0)
    $uiRunning  = ($uiProcs.Count -gt 0)

    $recPids = @()
    $uiPids  = @()
    $totalWsBytes = [int64]0
    $deltaCpuSec  = [double]0.0
    $newCpuByPid  = @{}

    foreach ($p in $recProcs) {
        $recPids += [int]$p.Id
        try {
            $totalWsBytes += [int64]$p.WorkingSet64
            $cpuSec = [double]$p.TotalProcessorTime.TotalSeconds
            $newCpuByPid[[int]$p.Id] = $cpuSec
            if ($ElapsedSeconds -gt 0 -and $PrevCpuByPid.ContainsKey([int]$p.Id)) {
                $diff = $cpuSec - [double]$PrevCpuByPid[[int]$p.Id]
                if ($diff -gt 0) {
                    $deltaCpuSec += $diff
                }
            }
        } catch {
            # Process may have exited mid-sample.
        }
    }
    foreach ($p in $uiProcs) {
        $uiPids += [int]$p.Id
    }

    $cpuPct = 0.0
    if ($ElapsedSeconds -gt 0 -and $LogicalCores -gt 0 -and $recRunning) {
        $cpuPct = 100.0 * $deltaCpuSec / ($ElapsedSeconds * $LogicalCores)
    }
    # PLAN uses decimal megabytes: 1 MB = 1,000,000 bytes.
    $wsMB = [double]$totalWsBytes / 1000000.0
    $wvChild = Get-WebView2ChildState -RecorderPids $recPids -UiPids $uiPids

    return @{
        Row = [PSCustomObject]@{
            Timestamp            = $NowUtc.ToString('o')
            RecorderRunning      = $(if ($recRunning) { 1 } else { 0 })
            RecorderCpuPct       = [Math]::Round($cpuPct, 4)
            RecorderWorkingSetMB = [Math]::Round($wsMB, 3)
            UiRunning            = $(if ($uiRunning) { 1 } else { 0 })
            WebView2ChildRunning = $(if ($wvChild) { 1 } else { 0 })
        }
        CpuByPid = $newCpuByPid
    }
}

function Wait-ForTargetProcess {
    param(
        [string]$TargetBaseName,
        [string]$DisplayProcess
    )
    $found = @(Get-Process -Name $TargetBaseName -ErrorAction SilentlyContinue)
    if ($found.Count -eq 0) {
        Write-Host "Waiting for $DisplayProcess to start... (Start the game yourself; press Ctrl+C to cancel)"
        while ($found.Count -eq 0) {
            Start-Sleep -Milliseconds 500
            $found = @(Get-Process -Name $TargetBaseName -ErrorAction SilentlyContinue)
        }
    }
    $pids = ($found | ForEach-Object { $_.Id }) -join ', '
    Write-Host "Found $DisplayProcess (PID: $pids)."
}

function Invoke-RecordMode {
    $gameBaseName     = Normalize-ProcessBaseName -Name $Process
    $recorderBaseName = Normalize-ProcessBaseName -Name $Recorder
    $displayGame      = "$gameBaseName.exe"
    $displayRecorder  = "$recorderBaseName.exe"

    if ([string]::IsNullOrWhiteSpace($Out)) {
        $dateStr = Get-Date -Format 'yyyy-MM-dd'
        $outRoot = Resolve-UserPath -PathValue (Join-Path 'scratch\perf' $dateStr)
    } else {
        $outRoot = Resolve-UserPath -PathValue $Out
    }
    $labelDir = Join-Path $outRoot $Label
    $pmPath   = Get-PresentMonPath

    if ($WhatIfPreference) {
        Write-Host '--- perf-ab.ps1 plan (WhatIf) ---'
        Write-Host "Mode:          Record"
        Write-Host "Label:         $Label"
        Write-Host "Game process:  $displayGame (match: $gameBaseName)"
        Write-Host "Recorder exe:  $displayRecorder (match: $recorderBaseName)"
        Write-Host "Seconds/run:   $Seconds"
        Write-Host "Runs:          $Runs"
        Write-Host "Output folder: $labelDir"
        Write-Host "PresentMon:    $pmPath ($($script:PresentMonVersion), SHA-256 $($script:PresentMonSha256))"
        for ($i = 1; $i -le $Runs; $i++) {
            $fCsv = Join-Path $labelDir "run-$i.frames.csv"
            $pCsv = Join-Path $labelDir "run-$i.proc.csv"
            Write-Host "Run $i files:   $fCsv | $pCsv"
        }
        Write-Host 'No processes started and no files written (-WhatIf).'
        return
    }

    Assert-PresentMonPermission
    $pmExe = Install-PresentMon

    if (-not (Test-Path -LiteralPath $labelDir)) {
        New-Item -ItemType Directory -Path $labelDir -Force | Out-Null
    }

    $meta = [ordered]@{
        label      = $Label
        process    = $displayGame
        recorder   = $displayRecorder
        seconds    = $Seconds
        runs       = $Runs
        presentmon = $script:PresentMonVersion
        startedUtc = (Get-Date).ToUniversalTime().ToString('o')
    }
    $meta | ConvertTo-Json -Depth 3 | Set-Content -LiteralPath (Join-Path $labelDir 'meta.json') -Encoding UTF8

    Wait-ForTargetProcess -TargetBaseName $gameBaseName -DisplayProcess $displayGame

    if ($Label -eq 'fn8') {
        $recCheck = @(Get-Process -Name $recorderBaseName -ErrorAction SilentlyContinue)
        if ($recCheck.Count -eq 0) {
            Write-Warning "Recorder '$displayRecorder' is not currently running. Start it before recording '-Label fn8'."
        }
    }

    $logicalCores = [Environment]::ProcessorCount

    for ($run = 1; $run -le $Runs; $run++) {
        Wait-ForTargetProcess -TargetBaseName $gameBaseName -DisplayProcess $displayGame

        $framesCsv = Join-Path $labelDir "run-$run.frames.csv"
        $procCsv   = Join-Path $labelDir "run-$run.proc.csv"
        if (Test-Path -LiteralPath $framesCsv) { Remove-Item -LiteralPath $framesCsv -Force }
        if (Test-Path -LiteralPath $procCsv)   { Remove-Item -LiteralPath $procCsv -Force }

        $sessionName = "fn8_perf_${PID}_r${run}"
        $pmArgs = @(
            '--process_name', $displayGame,
            '--output_file', $framesCsv,
            '--timed', $Seconds.ToString(),
            '--terminate_after_timed',
            '--no_console_stats',
            '--session_name', $sessionName,
            '--stop_existing_session'
        )

        Write-Host "[$Label] Starting run $run of $Runs ($Seconds s) for $displayGame..."
        $samples = New-Object 'System.Collections.Generic.List[object]'
        $prevCpuByPid = @{}
        $lastSampleUtc = (Get-Date).ToUniversalTime()

        # Take an initial baseline CPU sample before launching PresentMon.
        $initSample = Read-RecorderSampleState -RecorderBaseName $recorderBaseName -PrevCpuByPid $prevCpuByPid -NowUtc $lastSampleUtc -ElapsedSeconds 0 -LogicalCores $logicalCores
        $prevCpuByPid = $initSample.CpuByPid

        $pmProc = Start-Process -FilePath $pmExe -ArgumentList $pmArgs -NoNewWindow -PassThru
        # .NET fills ExitCode of a Start-Process -PassThru object only if the handle was read
        # while the process ran. Without this line ExitCode stays empty and the check below fails.
        $null = $pmProc.Handle
        $deadlineUtc = (Get-Date).ToUniversalTime().AddSeconds($Seconds + 30)

        try {
            while (-not $pmProc.HasExited) {
                Start-Sleep -Seconds 1
                $nowUtc = (Get-Date).ToUniversalTime()
                $elapsed = ($nowUtc - $lastSampleUtc).TotalSeconds
                $sample = Read-RecorderSampleState -RecorderBaseName $recorderBaseName -PrevCpuByPid $prevCpuByPid -NowUtc $nowUtc -ElapsedSeconds $elapsed -LogicalCores $logicalCores
                $prevCpuByPid = $sample.CpuByPid
                $lastSampleUtc = $nowUtc
                $samples.Add($sample.Row)

                if ($nowUtc -gt $deadlineUtc) {
                    Write-Warning "PresentMon exceeded timeout ($($Seconds + 30) s); stopping session $sessionName."
                    try { & $pmExe --session_name $sessionName --terminate_existing_session 2>$null | Out-Null } catch {}
                    if (-not $pmProc.HasExited) {
                        Stop-Process -Id $pmProc.Id -Force -ErrorAction SilentlyContinue
                    }
                    throw "PresentMon timed out on run $run."
                }
            }
        } finally {
            if ($null -ne $pmProc -and (-not $pmProc.HasExited)) {
                try { & $pmExe --session_name $sessionName --terminate_existing_session 2>$null | Out-Null } catch {}
                if (-not $pmProc.HasExited) {
                    Stop-Process -Id $pmProc.Id -Force -ErrorAction SilentlyContinue
                }
            }
        }

        if ($samples.Count -eq 0) {
            $nowUtc = (Get-Date).ToUniversalTime()
            $sample = Read-RecorderSampleState -RecorderBaseName $recorderBaseName -PrevCpuByPid $prevCpuByPid -NowUtc $nowUtc -ElapsedSeconds 0 -LogicalCores $logicalCores
            $samples.Add($sample.Row)
        }

        $samples | Export-Csv -LiteralPath $procCsv -NoTypeInformation -Encoding UTF8

        if ($pmProc.ExitCode -ne 0) {
            throw "PresentMon exited with code $($pmProc.ExitCode) on run $run."
        }
        if (-not (Test-Path -LiteralPath $framesCsv -PathType Leaf)) {
            throw "PresentMon did not produce $framesCsv. Ensure $displayGame was presenting frames."
        }
        Write-Host "[$Label] Completed run $run of $Runs -> $framesCsv"
    }

    Write-Host "All $Runs run(s) saved under $labelDir."
}

function Parse-InvariantDouble {
    param([string]$Text, [ref]$OutValue)
    if ([string]::IsNullOrWhiteSpace($Text)) { return $false }
    $t = $Text.Trim()
    if ($t -eq 'NA' -or $t -eq 'NaN') { return $false }
    return [double]::TryParse(
        $t,
        [System.Globalization.NumberStyles]::Float,
        [System.Globalization.CultureInfo]::InvariantCulture,
        $OutValue
    )
}

function Parse-BoolOrIntFlag {
    param($Value)
    if ($null -eq $Value) { return $false }
    $s = ([string]$Value).Trim().ToLowerInvariant()
    return ($s -eq '1' -or $s -eq 'true' -or $s -eq 'yes')
}

function Get-FrameCsvFilesForLabel {
    param(
        [string]$Folder,
        [string]$LabelName
    )
    $subDir = Join-Path $Folder $LabelName
    if (Test-Path -LiteralPath $subDir -PathType Container) {
        $frames = @(Get-ChildItem -LiteralPath $subDir -Filter '*.frames.csv' -File | Sort-Object Name)
        if ($frames.Count -gt 0) { return $frames }
        $anyCsv = @(Get-ChildItem -LiteralPath $subDir -Filter '*.csv' -File | Where-Object { $_.Name -notlike '*.proc.csv' } | Sort-Object Name)
        return $anyCsv
    }
    return @(Get-ChildItem -LiteralPath $Folder -Filter "$LabelName*frames*.csv" -File | Sort-Object Name)
}

function Get-ProcCsvFilesForLabel {
    param(
        [string]$Folder,
        [string]$LabelName
    )
    $subDir = Join-Path $Folder $LabelName
    if (Test-Path -LiteralPath $subDir -PathType Container) {
        return @(Get-ChildItem -LiteralPath $subDir -Filter '*.proc.csv' -File | Sort-Object Name)
    }
    return @(Get-ChildItem -LiteralPath $Folder -Filter "$LabelName*.proc.csv" -File | Sort-Object Name)
}

function Measure-LabelFrameStats {
    param([System.IO.FileInfo[]]$CsvFiles)

    $frameTimes = New-Object 'System.Collections.Generic.List[double]'
    $sumMs = [double]0.0

    foreach ($file in $CsvFiles) {
        $rows = @(Import-Csv -LiteralPath $file.FullName)
        if ($rows.Count -eq 0) { continue }

        $props = @($rows[0].PSObject.Properties | ForEach-Object { $_.Name })
        $col = $null
        foreach ($candidate in @('FrameTime', 'MsBetweenPresents', 'MsBetweenAppStart')) {
            $match = $props | Where-Object { $_ -ieq $candidate } | Select-Object -First 1
            if ($null -ne $match) {
                $col = $match
                break
            }
        }
        if ($null -eq $col) {
            throw "CSV '$($file.FullName)' has no FrameTime, MsBetweenPresents, or MsBetweenAppStart column."
        }

        foreach ($row in $rows) {
            [double]$val = 0.0
            if (Parse-InvariantDouble -Text ([string]$row.$col) -OutValue ([ref]$val)) {
                if ($val -gt 0.0) {
                    $frameTimes.Add($val)
                    $sumMs += $val
                }
            }
        }
    }

    if ($frameTimes.Count -eq 0) {
        throw 'No valid frame time rows found in CSV files.'
    }

    $sorted = $frameTimes.ToArray()
    [Array]::Sort($sorted)
    $count = $sorted.Length
    $meanMs = $sumMs / $count
    $avgFps = 1000.0 / $meanMs

    # 1% low FPS corresponds to the 99th percentile frame time (slowest 1% threshold).
    $p99Idx = [Math]::Min($count - 1, [int][Math]::Floor(0.99 * $count))
    $p99Ms  = $sorted[$p99Idx]
    $low1Fps = 1000.0 / $p99Ms

    return [PSCustomObject]@{
        FrameCount = $count
        AvgFps     = $avgFps
        Low1Fps    = $low1Fps
        MeanMs     = $meanMs
        P99Ms      = $p99Ms
    }
}

function Measure-RecorderStats {
    param([System.IO.FileInfo[]]$ProcFiles)

    $sampleCount   = 0
    $runningCount  = 0
    $cpuSum        = [double]0.0
    $maxCpu        = [double]0.0
    $maxWsMB       = [double]0.0
    $uiSeen        = $false
    $wvChildSeen   = $false

    foreach ($file in $ProcFiles) {
        $rows = @(Import-Csv -LiteralPath $file.FullName)
        foreach ($row in $rows) {
            $sampleCount++
            $isRunning = Parse-BoolOrIntFlag -Value $row.RecorderRunning
            if ($isRunning) {
                $runningCount++
            }
            [double]$cpu = 0.0
            if (Parse-InvariantDouble -Text ([string]$row.RecorderCpuPct) -OutValue ([ref]$cpu)) {
                if ($isRunning) {
                    $cpuSum += $cpu
                    if ($cpu -gt $maxCpu) { $maxCpu = $cpu }
                }
            }
            [double]$ws = 0.0
            if (Parse-InvariantDouble -Text ([string]$row.RecorderWorkingSetMB) -OutValue ([ref]$ws)) {
                if ($ws -gt $maxWsMB) { $maxWsMB = $ws }
            }
            if (Parse-BoolOrIntFlag -Value $row.UiRunning) {
                $uiSeen = $true
            }
            if (Parse-BoolOrIntFlag -Value $row.WebView2ChildRunning) {
                $wvChildSeen = $true
            }
        }
    }

    $meanCpu = 0.0
    if ($runningCount -gt 0) {
        $meanCpu = $cpuSum / $runningCount
    }

    return [PSCustomObject]@{
        SampleCount          = $sampleCount
        RunningCount         = $runningCount
        MeanCpuPct           = $meanCpu
        MaxCpuPct            = $maxCpu
        MaxWorkingSetMB      = $maxWsMB
        UiRunning            = $uiSeen
        WebView2ChildRunning = $wvChildSeen
    }
}

function Invoke-PerfCompare {
    param(
        [Parameter(Mandatory = $true)][string]$Folder,
        [switch]$Quiet
    )

    if (-not (Test-Path -LiteralPath $Folder -PathType Container)) {
        throw "Compare folder not found: $Folder"
    }

    $reasons = New-Object 'System.Collections.Generic.List[string]'
    $details = New-Object 'System.Collections.Generic.List[string]'

    $statsByLabel = @{}
    foreach ($lbl in @('off', 'shadowplay', 'fn8')) {
        $files = @(Get-FrameCsvFilesForLabel -Folder $Folder -LabelName $lbl)
        if ($files.Count -eq 0) {
            $reasons.Add("MISSING_DATA_$($lbl.ToUpperInvariant())")
            $details.Add("Missing frame CSV files for label '$lbl' in '$Folder'.")
        } else {
            $statsByLabel[$lbl] = Measure-LabelFrameStats -CsvFiles $files
        }
    }

    $spAvgCostPct  = $null
    $fn8AvgCostPct = $null
    $fn8Low1CostPct = $null

    if ($statsByLabel.ContainsKey('off') -and $statsByLabel.ContainsKey('shadowplay')) {
        $off = $statsByLabel['off']
        $sp  = $statsByLabel['shadowplay']
        $spAvgCostPct = (($off.AvgFps - $sp.AvgFps) / $off.AvgFps) * 100.0
    }

    if ($statsByLabel.ContainsKey('off') -and $statsByLabel.ContainsKey('fn8')) {
        $off = $statsByLabel['off']
        $fn8 = $statsByLabel['fn8']
        $fn8AvgCostPct  = (($off.AvgFps - $fn8.AvgFps) / $off.AvgFps) * 100.0
        $fn8Low1CostPct = (($off.Low1Fps - $fn8.Low1Fps) / $off.Low1Fps) * 100.0

        if ($null -ne $spAvgCostPct) {
            $allowedVsSp = $spAvgCostPct + $script:LimitShadowPlayDeltaPct
            if ($fn8AvgCostPct -gt $allowedVsSp) {
                $reasons.Add('LIMIT_SHADOWPLAY_DELTA')
                $details.Add(("fn8 FPS cost ({0:N2}%) exceeds ShadowPlay cost ({1:N2}%) + {2:N1} point ({3:N2}%)." -f $fn8AvgCostPct, $spAvgCostPct, $script:LimitShadowPlayDeltaPct, $allowedVsSp))
            }
        }
        if ($fn8AvgCostPct -gt $script:LimitFpsCostPct) {
            $reasons.Add('LIMIT_FPS_COST')
            $details.Add(("fn8 FPS cost ({0:N2}%) exceeds {1:N1}%." -f $fn8AvgCostPct, $script:LimitFpsCostPct))
        }
        if ($fn8Low1CostPct -gt $script:LimitLow1CostPct) {
            $reasons.Add('LIMIT_LOW1_COST')
            $details.Add(("fn8 1% low FPS cost ({0:N2}%) exceeds {1:N1}%." -f $fn8Low1CostPct, $script:LimitLow1CostPct))
        }
    }

    $procFiles = @(Get-ProcCsvFilesForLabel -Folder $Folder -LabelName 'fn8')
    $recStats  = $null
    if ($procFiles.Count -eq 0) {
        $reasons.Add('MISSING_RECORDER_LOG')
        $details.Add("Missing recorder sample CSV (*.proc.csv) for label 'fn8' in '$Folder'.")
    } else {
        $recStats = Measure-RecorderStats -ProcFiles $procFiles
        if ($recStats.RunningCount -eq 0) {
            $reasons.Add('RECORDER_NOT_RUNNING')
            $details.Add("Recorder was never observed running in fn8 *.proc.csv samples.")
        } else {
            if ($recStats.MeanCpuPct -gt $script:LimitRecorderCpuPct) {
                $reasons.Add('LIMIT_CPU')
                $details.Add(("Recorder mean CPU ({0:N2}%) exceeds {1:N1}% of total CPU." -f $recStats.MeanCpuPct, $script:LimitRecorderCpuPct))
            }
            if ($recStats.MaxWorkingSetMB -gt $script:LimitRecorderMemMB) {
                $reasons.Add('LIMIT_MEMORY')
                $details.Add(("Recorder peak working set ({0:N1} MB) exceeds {1:N1} MB." -f $recStats.MaxWorkingSetMB, $script:LimitRecorderMemMB))
            }
        }
        if ($recStats.UiRunning -or $recStats.WebView2ChildRunning) {
            $reasons.Add('LIMIT_UI_PROCESS')
            $details.Add("UI process detected during play (UiRunning=$($recStats.UiRunning), WebView2Child=$($recStats.WebView2ChildRunning)).")
        }
    }

    $passed = ($reasons.Count -eq 0)

    if (-not $Quiet) {
        Write-Host ''
        Write-Host "=== perf-ab compare: $Folder ==="
        foreach ($lbl in @('off', 'shadowplay', 'fn8')) {
            if ($statsByLabel.ContainsKey($lbl)) {
                $s = $statsByLabel[$lbl]
                $costStr = 'baseline'
                $lowCostStr = 'baseline'
                if ($lbl -ne 'off' -and $statsByLabel.ContainsKey('off')) {
                    $offS = $statsByLabel['off']
                    $cAvg = (($offS.AvgFps - $s.AvgFps) / $offS.AvgFps) * 100.0
                    $cLow = (($offS.Low1Fps - $s.Low1Fps) / $offS.Low1Fps) * 100.0
                    $costStr    = ("{0:+0.00;-0.00;0.00}%" -f $cAvg)
                    $lowCostStr = ("{0:+0.00;-0.00;0.00}%" -f $cLow)
                }
                Write-Host ("  {0,-10} frames={1,6}  avg={2,7:N2} FPS ({3})  1%low={4,7:N2} FPS ({5})" -f $lbl, $s.FrameCount, $s.AvgFps, $costStr, $s.Low1Fps, $lowCostStr)
            }
        }
        if ($null -ne $recStats) {
            Write-Host ("  recorder   samples={0} (running={1})  cpu_mean={2:N2}% (max={3:N2}%)  ws_peak={4:N1} MB  ui={5}  webview2_child={6}" -f $recStats.SampleCount, $recStats.RunningCount, $recStats.MeanCpuPct, $recStats.MaxCpuPct, $recStats.MaxWorkingSetMB, $recStats.UiRunning, $recStats.WebView2ChildRunning)
        }
        if ($passed) {
            Write-Host 'RESULT: PASS (all PLAN section 7 limits satisfied)' -ForegroundColor Green
        } else {
            Write-Host 'RESULT: FAIL' -ForegroundColor Red
            for ($i = 0; $i -lt $reasons.Count; $i++) {
                Write-Host "  [$($reasons[$i])] $($details[$i])" -ForegroundColor Red
            }
        }
        Write-Host ''
    }

    return [PSCustomObject]@{
        Passed         = $passed
        Reasons        = @($reasons)
        Details        = @($details)
        StatsByLabel   = $statsByLabel
        RecorderStats  = $recStats
        SpAvgCostPct   = $spAvgCostPct
        Fn8AvgCostPct  = $fn8AvgCostPct
        Fn8Low1CostPct = $fn8Low1CostPct
    }
}

function Invoke-SelfTestMode {
    $fixturesRoot = Join-Path (Join-Path $script:RepoRoot 'scripts') 'perf-fixtures'
    if (-not (Test-Path -LiteralPath $fixturesRoot -PathType Container)) {
        throw "Fixtures folder missing: $fixturesRoot"
    }

    $cases = @(
        @{ Name = 'pass';                  ExpectPass = $true;  ExpectReasons = @() },
        @{ Name = 'fail-shadowplay-delta'; ExpectPass = $false; ExpectReasons = @('LIMIT_SHADOWPLAY_DELTA') },
        @{ Name = 'fail-fps-cost';         ExpectPass = $false; ExpectReasons = @('LIMIT_FPS_COST') },
        @{ Name = 'fail-low1-cost';        ExpectPass = $false; ExpectReasons = @('LIMIT_LOW1_COST') },
        @{ Name = 'fail-cpu';              ExpectPass = $false; ExpectReasons = @('LIMIT_CPU') },
        @{ Name = 'fail-memory';           ExpectPass = $false; ExpectReasons = @('LIMIT_MEMORY') },
        @{ Name = 'fail-ui-process';       ExpectPass = $false; ExpectReasons = @('LIMIT_UI_PROCESS') },
        @{ Name = 'fail-webview2-child';   ExpectPass = $false; ExpectReasons = @('LIMIT_UI_PROCESS') }
    )

    $failures = 0
    Write-Host "Running perf-ab self-test against $fixturesRoot"

    foreach ($case in $cases) {
        $caseDir = Join-Path $fixturesRoot $case.Name
        if (-not (Test-Path -LiteralPath $caseDir -PathType Container)) {
            Write-Host "  FAIL  $($case.Name): missing fixture folder $caseDir" -ForegroundColor Red
            $failures++
            continue
        }

        $res = Invoke-PerfCompare -Folder $caseDir -Quiet
        $actualReasons   = @($res.Reasons | Sort-Object)
        $expectedReasons = @($case.ExpectReasons | Sort-Object)
        $reasonsMatch    = ($actualReasons.Count -eq $expectedReasons.Count)
        if ($reasonsMatch) {
            for ($i = 0; $i -lt $actualReasons.Count; $i++) {
                if ($actualReasons[$i] -ne $expectedReasons[$i]) {
                    $reasonsMatch = $false
                    break
                }
            }
        }

        if (($res.Passed -ne $case.ExpectPass) -or (-not $reasonsMatch)) {
            Write-Host ("  FAIL  {0}: expected Passed={1} Reasons=[{2}], got Passed={3} Reasons=[{4}]" -f $case.Name, $case.ExpectPass, ($expectedReasons -join ','), $res.Passed, ($actualReasons -join ',')) -ForegroundColor Red
            $failures++
        } else {
            $tag = $(if ($res.Passed) { 'PASS' } else { ($actualReasons -join ',') })
            Write-Host ("  ok    {0,-24} -> {1}" -f $case.Name, $tag)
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
# Entry point
# ---------------------------------------------------------------------------------------------
switch ($PSCmdlet.ParameterSetName) {
    'Record' {
        Invoke-RecordMode
        exit 0
    }
    'Compare' {
        $comparePath = Resolve-UserPath -PathValue $Compare
        $result = Invoke-PerfCompare -Folder $comparePath
        if ($result.Passed) { exit 0 } else { exit 1 }
    }
    'SelfTest' {
        Invoke-SelfTestMode
    }
    default {
        throw "Unknown parameter set: $($PSCmdlet.ParameterSetName)"
    }
}
