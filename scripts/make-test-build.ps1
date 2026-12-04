<#
.SYNOPSIS
Builds the fn8 clip test build: fn8.exe and the FFmpeg DLLs in scratch\fn8-test.

.DESCRIPTION
1. Runs `cargo build --release -p fn8`.
2. Removes the old exe and DLL files from scratch\fn8-test (no other files).
3. Copies fn8.exe and the FFmpeg DLLs of the pinned build (.dev, from scripts\dev-setup.ps1)
   into scratch\fn8-test. Nothing else is copied. A copy outside the cargo target folder
   runs without the cargo runner, because Windows loads DLLs from the exe folder.
4. Prints the command for the clip test (docs\clip-test.md).

It starts nothing, opens no window and changes no setting.

.EXAMPLE
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/make-test-build.ps1
#>
$ErrorActionPreference = 'Stop'

# Keep equal to $FfmpegDir in scripts\dev-setup.ps1.
$FfmpegDir = 'ffmpeg-8.1.3-lgpl-shared-20261130'

$repo = Split-Path -Parent $PSScriptRoot
$dllDir = Join-Path $repo ".dev\$FfmpegDir\bin"
if (-not (Test-Path -LiteralPath $dllDir)) {
    throw "FFmpeg is missing ($dllDir). Run: powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev-setup.ps1"
}

Push-Location $repo
try {
    & cargo build --release -p fn8
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed with exit code $LASTEXITCODE" }
    $metadata = & cargo metadata --format-version 1 --no-deps | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw "cargo metadata failed with exit code $LASTEXITCODE" }
} finally {
    Pop-Location
}

$exe = Join-Path $metadata.target_directory 'release\fn8.exe'
if (-not (Test-Path -LiteralPath $exe)) { throw "The build made no $exe" }

$out = Join-Path $repo 'scratch\fn8-test'
New-Item -ItemType Directory -Force -Path $out | Out-Null
Get-ChildItem -LiteralPath $out -File | Where-Object { $_.Extension -in '.exe', '.dll' } | Remove-Item -Force

Copy-Item -LiteralPath $exe -Destination $out
$dlls = Get-ChildItem -LiteralPath $dllDir -Filter '*.dll' -File
if ($dlls.Count -eq 0) { throw "No FFmpeg DLLs in $dllDir" }
$dlls | Copy-Item -Destination $out

$size = (Get-Item -LiteralPath (Join-Path $out 'fn8.exe')).Length / 1MB
Write-Host ("Test build ready: {0} (fn8.exe {1:N1} MiB, {2} FFmpeg DLLs)" -f $out, $size, $dlls.Count)
Write-Host ''
Write-Host 'Start the clip test with this command:'
Write-Host ("& `"{0}`" --game Overwatch.exe" -f (Join-Path $out 'fn8.exe'))
