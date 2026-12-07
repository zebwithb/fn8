<#
.SYNOPSIS
  Installs the pinned FFmpeg (LGPL, shared) and libclang build tools for fn8 and links them into this checkout.

.DESCRIPTION
  Tools go to %LOCALAPPDATA%\fn8-dev\ (outside every checkout, shared by all git worktrees).
  The script then fills <repo>\.dev\ with hardlinks to the files that the build and the tests use.
  .cargo\config.toml and scripts\with-dev-path.cmd read the tools through .dev\.
  .dev is NOT a junction: `git worktree remove` follows junctions and would empty the shared folder.
  Deleting .dev (or the whole worktree) deletes only the links.
  No admin rights, no environment variable changes, no registry writes. Safe to run again.

.PARAMETER Check
  Verify only. Download nothing, change nothing. Exit 1 on any missing or wrong file.

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev-setup.ps1
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev-setup.ps1 -Check
#>
[CmdletBinding()]
param([switch]$Check)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'   # The PowerShell 5.1 progress bar makes downloads very slow.

# ---------------------------------------------------------------------------------------------
# Pins. When you change a pin, also change the folder names in .cargo\config.toml and
# scripts\with-dev-path.cmd. -Check fails if they do not match.
# ---------------------------------------------------------------------------------------------
# FFmpeg-Builds (formerly BtbN/FFmpeg-Builds) month-end release. Month-end releases are kept long term,
# daily ones are pruned. FFmpeg 8.1.3 release branch, win64, LGPL, shared (DLL + MSVC import .lib + headers).
$FfmpegDir    = 'ffmpeg-8.1.3-lgpl-shared-20261130'
$FfmpegUrl    = 'https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/autobuild-2026-11-30-12-45/ffmpeg-n8.1.3-1018-g945159fc5b-win64-lgpl-shared-8.1.zip'
$FfmpegSha256 = 'ee25bbe9f737686b2184ff119cada3f3db3371e73d9a5839c63feaee84537d4e'

# libclang.dll for bindgen (rusty_ffmpeg build script), from the PyPI "libclang" wheel (LLVM 18.1.1).
$ClangDir    = 'libclang-18.1.1'
$ClangUrl    = 'https://files.pythonhosted.org/packages/0b/2d/3f480b1e1d31eb3d6de5e3ef641954e5c67430d5ac93b7fa7e07589576c7/libclang-18.1.1-py2.py3-none-win_amd64.whl'
$ClangSha256 = '4dd2d3b82fab35e2bf9ca717d7b63ac990a3519c7e312f19fa8e86dcc712f7fb'

# rife-ncnn-vulkan (MIT) for the Smooth export of fn8-export (WP-X2), Windows release 20221029.
# The script keeps 4 items of the 431 MB archive: the exe, vcomp140.dll, the rife-v4.6 model and
# the license (as LICENSE-rife-ncnn-vulkan.txt). scripts\publish.ps1 copies them next to fn8-ui.exe.
$RifeDir    = 'rife-ncnn-vulkan-20221029'
$RifeUrl    = 'https://github.com/nihui/rife-ncnn-vulkan/releases/download/20221029/rife-ncnn-vulkan-20221029-windows.zip'
$RifeSha256 = 'd8e4d772d26cd8006ef0ad0bc82eb191b53c68677d1ae2f42506d74cbbbea606'

# sherpa-onnx (Apache-2.0) prebuilt Windows libraries for fn8-subtitles (WP-SB2): onnxruntime.dll and
# sherpa-onnx-c-api.dll. The sherpa-onnx-sys build script would download this archive with no check;
# .cargo\config.toml points SHERPA_ONNX_ARCHIVE_DIR at this pinned copy instead.
$SherpaDir     = 'sherpa-onnx-2.0.3'
$SherpaArchive = 'sherpa-onnx-v2.0.3-win-x64-shared-MT-Release-lib.tar.bz2'
$SherpaUrl     = "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.3/$SherpaArchive"
$SherpaSha256  = '61a0b0371b54554c65068f994c83de482e78928fa9d0b7dfb7c35a451595e7fb'

# SHA-256 of the files that the build and the runtime use, relative to %LOCALAPPDATA%\fn8-dev.
$FileHashes = [ordered]@{
    "$FfmpegDir\bin\avcodec-62.dll"    = '20c9273f71fd94bb9b55b6f57493101c1bf211a02a4b987e77e4707d9eef0da0'
    "$FfmpegDir\bin\avdevice-62.dll"   = '8cf5d055fd305a9a201246463c7659a3619813b0faa2619d5e536a4cef1e3051'
    "$FfmpegDir\bin\avfilter-11.dll"   = 'a9af0928a3b91d8d53f1ec230e3772bc2ba76a742da70af6d5ea2df974c99339'
    "$FfmpegDir\bin\avformat-62.dll"   = 'b8cd8fb5ed6cd12825b1c4bd2b5f62f04120a8214ee6a969b861f0f40cd56c04'
    "$FfmpegDir\bin\avutil-60.dll"     = '0b1870622b21d574c1a3a47e4d3f8cd60a01f699c2eefb8ed6a1798e641e107d'
    "$FfmpegDir\bin\swresample-6.dll"  = 'a2678653b0111da64b1514a995265ce0f7b055c7b71aade6d293d1c8fd38fa16'
    "$FfmpegDir\bin\swscale-9.dll"     = '97587940fa9003e2b245b8b5fea040c57c0dd1561cfa05b0cd0e93b29a4aad28'
    "$FfmpegDir\bin\ffmpeg.exe"        = 'fba2d2584579a961c879d58491d572fc805ceb60c67c959c4c0d8405d1a65cb9'
    "$FfmpegDir\lib\avcodec.lib"       = '6451945c0e56880ed78c53343e3b47b8a317dff7509bf4ba968ff063cb288cba'
    "$FfmpegDir\lib\avdevice.lib"      = 'fa1d09bb48c75d524b7fd4438749302cbe98fdfe54dd7aece01673fa874ce1de'
    "$FfmpegDir\lib\avfilter.lib"      = '884f974c9e3ab67b5ffae3c595ee6c1ab312f6b45278b018921cea05874059fe'
    "$FfmpegDir\lib\avformat.lib"      = 'ced88da76f229557b62a16115a3cbf3b49f2cb395c00b217bf124769174c38e6'
    "$FfmpegDir\lib\avutil.lib"        = '19336626f3155d72ea5ce0e625a301052f3bab6fa9d5e57093773b6290261815'
    "$FfmpegDir\lib\swresample.lib"    = '50a4f7b4163d3eea1518032837f65183bc86329ab63d34872b3cb36ec03d077c'
    "$FfmpegDir\lib\swscale.lib"       = '5e41d5749ad7c417b1298e279976ff8473708fc85aed5e3f69542c55efb6b6de'
    "$ClangDir\libclang.dll"           = 'b13ec96d9a036d6c6c36dd09e00415ead7acc7fcfd40e721bf33ea86b3490f9d'
    "$RifeDir\rife-ncnn-vulkan.exe"    = '4b970319db2814c82b15fceed8193151560a676a9eb63f20d4877be77b98f44f'
    "$RifeDir\vcomp140.dll"            = '54fe6b087528b33c2969143d811eb62f1bd49071d37de9db0745fc079764d698'
    "$RifeDir\rife-v4.6\flownet.bin"   = 'f334ed2260149ce0188a6dcf049844e8b0cdd912e01cbcfb63553157d2508958'
    "$RifeDir\rife-v4.6\flownet.param" = '28df14d57a225725ee5386f52eba422488450d37c9f40800ed4f62e8ba846692'
    "$RifeDir\LICENSE-rife-ncnn-vulkan.txt" = 'de18cbedb0c3b0d1eeb9ccac3988cdf69c21fa89039cd97dd8846cb68f661f81'
    "$SherpaDir\$SherpaArchive"        = $SherpaSha256
}

# Capabilities that fn8 needs from ffmpeg.exe (checked with the same DLLs that fn8 loads).
$NeedEncoders = @('h264_nvenc', 'av1_nvenc', 'aac')
$NeedMuxers   = @('mp4')
$NeedHwaccels = @('d3d11va')

# ---------------------------------------------------------------------------------------------

$RepoRoot = Split-Path -Parent $PSScriptRoot
$Base     = Join-Path $env:LOCALAPPDATA 'fn8-dev'
$DevDir   = Join-Path $RepoRoot '.dev'
$script:Failures = 0

function Write-Ok([string]$Message)   { Write-Host "  ok    $Message" }
function Write-Fail([string]$Message) { Write-Host "  FAIL  $Message"; $script:Failures++ }

function Get-Sha256([string]$Path) {
    return (Get-FileHash -Algorithm SHA256 -LiteralPath $Path).Hash.ToLowerInvariant()
}

function Save-Download([string]$Url, [string]$Sha256, [string]$Destination) {
    $part = "$Destination.$PID.part"
    Write-Host "Downloading $Url"
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    Invoke-WebRequest -UseBasicParsing -Uri $Url -OutFile $part
    $actual = Get-Sha256 $part
    if ($actual -ne $Sha256) {
        Remove-Item -LiteralPath $part -Force
        throw "SHA-256 mismatch for $Url`n  expected $Sha256`n  actual   $actual"
    }
    Move-Item -LiteralPath $part -Destination $Destination -Force
}

function Install-Ffmpeg {
    $final = Join-Path $Base $FfmpegDir
    if (Test-Path -LiteralPath $final) { return }
    $zip = Join-Path $Base "$FfmpegDir.zip"
    if (-not ((Test-Path -LiteralPath $zip) -and (Get-Sha256 $zip) -eq $FfmpegSha256)) {
        Save-Download $FfmpegUrl $FfmpegSha256 $zip
    }
    $staging = Join-Path $Base "$FfmpegDir.$PID.tmp"
    if (Test-Path -LiteralPath $staging) { Remove-Item -LiteralPath $staging -Recurse -Force }
    Write-Host "Extracting $zip"
    [IO.Compression.ZipFile]::ExtractToDirectory($zip, $staging)
    # The zip holds one top folder (ffmpeg-n8.1.3-...-win64-lgpl-shared-8.1). Use its content.
    $top = @(Get-ChildItem -LiteralPath $staging -Directory)
    if ($top.Count -ne 1) { throw "Unexpected layout in $zip" }
    Move-Item -LiteralPath $top[0].FullName -Destination $final
    Remove-Item -LiteralPath $staging -Recurse -Force
    Remove-Item -LiteralPath $zip -Force
}

function Install-Libclang {
    $final = Join-Path $Base $ClangDir
    if (Test-Path -LiteralPath $final) { return }
    $whl = Join-Path $Base "$ClangDir.whl"
    if (-not ((Test-Path -LiteralPath $whl) -and (Get-Sha256 $whl) -eq $ClangSha256)) {
        Save-Download $ClangUrl $ClangSha256 $whl
    }
    $staging = Join-Path $Base "$ClangDir.$PID.tmp"
    if (Test-Path -LiteralPath $staging) { Remove-Item -LiteralPath $staging -Recurse -Force }
    New-Item -ItemType Directory -Path $staging | Out-Null
    Write-Host "Extracting libclang.dll from $whl"
    $archive = [IO.Compression.ZipFile]::OpenRead($whl)
    try {
        foreach ($entry in $archive.Entries) {
            if ($entry.FullName -like '*/clang/native/libclang.dll' -or $entry.FullName -like '*.dist-info/LICENSE.TXT') {
                [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, (Join-Path $staging $entry.Name), $true)
            }
        }
    } finally {
        $archive.Dispose()
    }
    Move-Item -LiteralPath $staging -Destination $final
    Remove-Item -LiteralPath $whl -Force
}

function Install-Rife {
    $final = Join-Path $Base $RifeDir
    if (Test-Path -LiteralPath $final) { return }
    $zip = Join-Path $Base "$RifeDir.zip"
    if (-not ((Test-Path -LiteralPath $zip) -and (Get-Sha256 $zip) -eq $RifeSha256)) {
        Save-Download $RifeUrl $RifeSha256 $zip
    }
    $staging = Join-Path $Base "$RifeDir.$PID.tmp"
    if (Test-Path -LiteralPath $staging) { Remove-Item -LiteralPath $staging -Recurse -Force }
    New-Item -ItemType Directory -Path (Join-Path $staging 'rife-v4.6') | Out-Null
    Write-Host "Extracting the Smooth helper from $zip"
    # The zip holds one top folder (rife-ncnn-vulkan-20221029-windows). Keep 4 items of it.
    $keep = @{
        'rife-ncnn-vulkan.exe'   = 'rife-ncnn-vulkan.exe'
        'vcomp140.dll'           = 'vcomp140.dll'
        'LICENSE'                = 'LICENSE-rife-ncnn-vulkan.txt'
        'rife-v4.6/flownet.bin'   = 'rife-v4.6\flownet.bin'
        'rife-v4.6/flownet.param' = 'rife-v4.6\flownet.param'
    }
    $archive = [IO.Compression.ZipFile]::OpenRead($zip)
    try {
        foreach ($entry in $archive.Entries) {
            $inner = $entry.FullName -replace '^[^/]+/', ''
            if ($keep.ContainsKey($inner)) {
                [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, (Join-Path $staging $keep[$inner]), $true)
            }
        }
    } finally {
        $archive.Dispose()
    }
    $count = @(Get-ChildItem -LiteralPath $staging -Recurse -File).Count
    if ($count -ne $keep.Count) { throw "Unexpected layout in $zip ($count of $($keep.Count) files)" }
    Move-Item -LiteralPath $staging -Destination $final
    Remove-Item -LiteralPath $zip -Force
}

function Install-Sherpa {
    $archive = Join-Path $Base "$SherpaDir\$SherpaArchive"
    if ((Test-Path -LiteralPath $archive) -and (Get-Sha256 $archive) -eq $SherpaSha256) { return }
    New-Item -ItemType Directory -Path (Join-Path $Base $SherpaDir) -Force | Out-Null
    Save-Download $SherpaUrl $SherpaSha256 $archive
}

function Get-LinkedFiles {
    # Paths relative to $Base of every file that .dev must hold.
    $ff = Join-Path $Base $FfmpegDir
    $files = @()
    $files += Get-ChildItem -LiteralPath (Join-Path $ff 'bin') -Filter '*.dll' -File
    $files += Get-ChildItem -LiteralPath (Join-Path $ff 'lib') -Filter '*.lib' -File
    $files += Get-ChildItem -LiteralPath (Join-Path $ff 'include') -Recurse -File
    $files += Get-Item -LiteralPath (Join-Path $Base "$ClangDir\libclang.dll")
    $files += Get-ChildItem -LiteralPath (Join-Path $Base $RifeDir) -Recurse -File
    $files += Get-Item -LiteralPath (Join-Path $Base "$SherpaDir\$SherpaArchive")
    $prefix = $Base.TrimEnd('\').Length + 1
    return @($files | ForEach-Object { $_.FullName.Substring($prefix) })
}

function Test-SameFile([IO.FileInfo]$A, [IO.FileInfo]$B) {
    # Hardlinks share size and write time. A copy made by Copy-Item keeps both as well.
    return $A.Exists -and $B.Exists -and $A.Length -eq $B.Length -and $A.LastWriteTimeUtc -eq $B.LastWriteTimeUtc
}

function Sync-DevLinks {
    $item = Get-Item -LiteralPath $DevDir -Force -ErrorAction SilentlyContinue
    if ($null -ne $item -and ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        # Old layout: .dev was a junction. A non-recursive delete removes only the link.
        [IO.Directory]::Delete($DevDir, $false)
        Write-Host "Removed old junction $DevDir"
        $item = $null
    }
    if ($null -eq $item) { New-Item -ItemType Directory -Path $DevDir | Out-Null }

    $wanted = Get-LinkedFiles
    $made = 0
    foreach ($rel in $wanted) {
        $src = Join-Path $Base $rel
        $dst = Join-Path $DevDir $rel
        if (Test-SameFile ([IO.FileInfo]$src) ([IO.FileInfo]$dst)) { continue }
        if (Test-Path -LiteralPath $dst) { Remove-Item -LiteralPath $dst -Force }
        $parent = Split-Path -Parent $dst
        if (-not (Test-Path -LiteralPath $parent)) { New-Item -ItemType Directory -Path $parent | Out-Null }
        try {
            New-Item -ItemType HardLink -Path $dst -Target $src | Out-Null
        } catch {
            # Hardlinks need the same volume. Fall back to a copy.
            Copy-Item -LiteralPath $src -Destination $dst -Force
        }
        $made++
    }
    # Remove tool folders of older pins. They hold only links or copies.
    foreach ($entry in @(Get-ChildItem -LiteralPath $DevDir -Force)) {
        if (@($FfmpegDir, $ClangDir, $RifeDir, $SherpaDir) -notcontains $entry.Name) {
            if ($entry.PSIsContainer) { [IO.Directory]::Delete($entry.FullName, $true) } else { Remove-Item -LiteralPath $entry.FullName -Force }
        }
    }
    Write-Host "Linked $made new file(s) into $DevDir ($($wanted.Count) in total)"
}

function Test-DevLinks {
    $item = Get-Item -LiteralPath $DevDir -Force -ErrorAction SilentlyContinue
    if ($null -eq $item) { Write-Fail "$DevDir is missing (run scripts/dev-setup.ps1)"; return }
    if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) {
        Write-Fail "$DevDir is a junction or symlink (unsafe with git worktree remove; run scripts/dev-setup.ps1)"
        return
    }
    try { $wanted = @(Get-LinkedFiles) } catch { Write-Fail "cannot list tool files in ${Base}: $_"; return }
    $bad = @($wanted | Where-Object { -not (Test-SameFile ([IO.FileInfo](Join-Path $Base $_)) ([IO.FileInfo](Join-Path $DevDir $_))) })
    if ($bad.Count -gt 0) {
        Write-Fail "$($bad.Count) of $($wanted.Count) files in .dev are missing or differ in size or time, first: .dev\$($bad[0])"
        return
    }
    # The DLLs, import libraries and libclang.dll in .dev must also match the pinned SHA-256.
    $hashed = 0
    foreach ($rel in $FileHashes.Keys) {
        if ($wanted -notcontains $rel) { continue }
        $actual = Get-Sha256 (Join-Path $DevDir $rel)
        if ($actual -ne $FileHashes[$rel]) { Write-Fail "wrong SHA-256 for .dev\$rel ($actual)"; return }
        $hashed++
    }
    Write-Ok ".dev holds all $($wanted.Count) files (hardlinks to $Base), $hashed match pinned SHA-256"
}

function Test-Files {
    $before = $script:Failures
    foreach ($rel in $FileHashes.Keys) {
        $path = Join-Path $Base $rel
        if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { Write-Fail "missing $path"; continue }
        $actual = Get-Sha256 $path
        if ($actual -ne $FileHashes[$rel]) { Write-Fail "wrong SHA-256 for $path ($actual)" }
    }
    if ($script:Failures -eq $before) { Write-Ok "$($FileHashes.Count) pinned files match SHA-256" }
    foreach ($dir in @('libavcodec', 'libavformat', 'libavutil', 'libavdevice', 'libavfilter', 'libswresample', 'libswscale')) {
        $path = Join-Path $Base "$FfmpegDir\include\$dir\version.h"
        if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { Write-Fail "missing $path" }
    }
}

function Test-RepoPins {
    # The repo files must name the same tool folders as this script.
    $config = Join-Path $RepoRoot '.cargo\config.toml'
    $runner = Join-Path $RepoRoot 'scripts\with-dev-path.cmd'
    foreach ($pair in @(@($config, $FfmpegDir), @($config, $ClangDir), @($config, $SherpaDir), @($runner, $FfmpegDir))) {
        if (-not (Test-Path -LiteralPath $pair[0])) { Write-Fail "missing $($pair[0])"; continue }
        if (-not (Select-String -LiteralPath $pair[0] -SimpleMatch $pair[1] -Quiet)) {
            Write-Fail "$($pair[0]) does not name $($pair[1])"
        }
    }
}

function Test-FfmpegCapabilities {
    $exe = Join-Path $Base "$FfmpegDir\bin\ffmpeg.exe"
    if (-not (Test-Path -LiteralPath $exe)) { Write-Fail "missing $exe"; return }
    # ffmpeg.exe is a console program: it runs in this console, it opens no window.
    $encoders = (& $exe -hide_banner -loglevel error -encoders) -join "`n"
    $muxers   = (& $exe -hide_banner -loglevel error -muxers) -join "`n"
    $hwaccels = (& $exe -hide_banner -loglevel error -hwaccels) -join "`n"
    $version  = @(& $exe -hide_banner -loglevel error -version)
    foreach ($name in $NeedEncoders) {
        if ($encoders -match "(?m)^\s*\S+\s+$name\s") { Write-Ok "encoder $name" } else { Write-Fail "encoder $name not found" }
    }
    foreach ($name in $NeedMuxers) {
        if ($muxers -match "(?m)^\s*E\S*\s+$name\s") { Write-Ok "muxer $name" } else { Write-Fail "muxer $name not found" }
    }
    foreach ($name in $NeedHwaccels) {
        if ($hwaccels -match "(?m)^$name\s*$") { Write-Ok "hwaccel $name" } else { Write-Fail "hwaccel $name not found" }
    }
    $config = ($version -join "`n")
    if ($config -match '--enable-gpl' -or $config -match '--enable-nonfree') {
        Write-Fail 'ffmpeg build is not LGPL (found --enable-gpl or --enable-nonfree)'
    } else {
        Write-Ok "LGPL build: $($version[0])"
    }
}

Add-Type -AssemblyName System.IO.Compression.FileSystem

if (-not $Check) {
    if (-not (Test-Path -LiteralPath $Base)) { New-Item -ItemType Directory -Path $Base | Out-Null }
    # Several worktrees can run this script at the same time. One installs, the others wait.
    $mutex = New-Object System.Threading.Mutex($false, 'Local\fn8-dev-setup')
    $owned = $false
    try {
        try {
            $owned = $mutex.WaitOne([TimeSpan]::FromMinutes(20))
        } catch [System.Threading.AbandonedMutexException] {
            $owned = $true   # A previous run died. Its staging folders have unique names, so continue.
        }
        if (-not $owned) { throw 'Timed out waiting for another dev-setup run.' }
        Install-Ffmpeg
        Install-Libclang
        Install-Rife
        Install-Sherpa
        Sync-DevLinks
    } finally {
        if ($owned) { $mutex.ReleaseMutex() }
        $mutex.Dispose()
    }
}

Write-Host "fn8 dev tools check ($RepoRoot)"
Test-DevLinks
Test-Files
Test-RepoPins
Test-FfmpegCapabilities

if ($script:Failures -gt 0) {
    Write-Host "$($script:Failures) check(s) failed."
    exit 1
}
Write-Host 'All checks passed.'
exit 0
