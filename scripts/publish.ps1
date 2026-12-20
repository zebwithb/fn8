<#
.SYNOPSIS
  Builds fn8 in release mode and writes an update package for the in-app update.

.DESCRIPTION
  The integrator runs this script on this PC after a merge (docs/install.md).

  1. It builds fn8.exe, fn8-update.exe, fn8-setup.exe and the app fn8-ui.exe
     (crate fn8-app, the GPUI window) in release mode.
  2. It writes the package folder %LOCALAPPDATA%\fn8\updates\<version>+<sha>\
     with the 3 programs, the 2 DLLs of sherpa-onnx (subtitles), the FFmpeg DLLs, the Smooth helper (rife-ncnn-vulkan.exe,
     vcomp140.dll, the rife-v4.6 model folder and LICENSE-rife-ncnn-vulkan.txt,
     from .dev\rife-ncnn-vulkan-20221029), manifest.json (version, sha,
     built_at, notes, and the SHA-256 and size of each file) and manifest.sig
     (the Ed25519 signature of manifest.json with the release key).
     version = <major>.<minor> of the workspace, then the number of commits.
     notes   = the bullets of the CHANGELOG.md section of this version. Without that
               section: the subjects of the merge commits since the previous package.
  3. It never touches the install folder, unless you give -Install.

  The installed app finds the package within an hour, or at once with Check
  in Settings > App, and shows "Update ready". scripts/release.ps1 puts the
  package on GitHub Releases for other PCs.

.PARAMETER Key
  The private release key (fn8-update --keygen). Default: $env:FN8_RELEASE_KEY,
  else %LOCALAPPDATA%\fn8-release\release.key. Its public key must be in
  TRUSTED_KEYS (crates/fn8-update/src/sign.rs), else --pack stops.

.PARAMETER Install
  Also install the package now: the first install, or a direct install while
  fn8 does not run. It makes the fn8 shortcut on the Desktop and in the Start
  menu.

.PARAMETER AllowDirty
  Publish although the working tree has uncommitted changes (tests only: the
  sha then does not name the built code).

.PARAMETER DryRun
  Write the package folder only, to check its content: no build, no
  manifest, no install. It copies the programs that target\release already
  has, the FFmpeg DLLs and the Smooth helper, then lists the files. Set
  FN8_UPDATES_DIR to a folder in scratch\ for a test.

.PARAMETER BuildOnly
  Build the 3 programs in release mode with the flags of a package (step 3)
  and stop: no package folder, no manifest, no updater run. To check the
  built programs, for example with fn8-ui.exe --smoke on a scratch profile.

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts/publish.ps1 -Install
#>
param(
    [string]$Key,
    [switch]$Install,
    [switch]$AllowDirty,
    [switch]$DryRun,
    [switch]$BuildOnly
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$repo = Split-Path -Parent $PSScriptRoot
Set-Location $repo

function Invoke-Checked([string]$What, [scriptblock]$Command) {
    & $Command
    if ($LASTEXITCODE -ne 0) { throw "$What failed with exit code $LASTEXITCODE." }
}

# fn8-update.exe has no console window: start it, wait for it, return its exit code.
# --console makes it print its log in this window.
function Invoke-Updater([string]$Exe, [string[]]$Arguments) {
    $quoted = $Arguments | ForEach-Object { if ($_ -match '\s') { '"' + $_ + '"' } else { $_ } }
    $process = Start-Process -FilePath $Exe -ArgumentList ($quoted -join ' ') -Wait -NoNewWindow -PassThru
    return $process.ExitCode
}

# 1. The commit to publish.
if (-not $AllowDirty -and -not $DryRun -and -not $BuildOnly -and (git status --porcelain)) {
    throw 'The working tree has uncommitted changes. Commit them first, or use -AllowDirty for a test.'
}
$cargoToml = Get-Content (Join-Path $repo 'Cargo.toml') -Raw
if ($cargoToml -notmatch '(?ms)^\[workspace\.package\][^\[]*?^version\s*=\s*"(\d+)\.(\d+)\.\d+"') {
    throw 'Cargo.toml has no version in [workspace.package].'
}
$major, $minor = $Matches[1], $Matches[2]
$count = (git rev-list --count HEAD).Trim()
$version = "$major.$minor.$count"
$sha = (git rev-parse --short=7 HEAD).Trim()
Write-Host "fn8 $version ($sha)"

$updates = if ($env:FN8_UPDATES_DIR) { $env:FN8_UPDATES_DIR } else { Join-Path $env:LOCALAPPDATA 'fn8\updates' }
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $repo 'target' }
if (-not $Key) {
    $Key = if ($env:FN8_RELEASE_KEY) { $env:FN8_RELEASE_KEY } else { Join-Path $env:LOCALAPPDATA 'fn8-release\release.key' }
}
if (-not $DryRun -and -not $BuildOnly -and -not (Test-Path $Key)) {
    throw "No release key at $Key. Make one with 'fn8-update --keygen $Key', add the printed public key to TRUSTED_KEYS in crates/fn8-update/src/sign.rs, commit, then publish."
}

# 2. The notes. Fallback: the merge subjects since the previous package.
$previous = Get-ChildItem $updates -Directory -ErrorAction SilentlyContinue |
    ForEach-Object {
        $file = Join-Path $_.FullName 'manifest.json'
        if (Test-Path $file) { Get-Content $file -Raw | ConvertFrom-Json }
    } |
    Where-Object { $_.sha -ne $sha } |
    Sort-Object { [version]$_.version }, built_at |
    Select-Object -Last 1
$range = @('-n', '5', 'HEAD')
if ($previous) {
    # A redirected native error stream stops Windows PowerShell 5.1 under 'Stop'.
    $ErrorActionPreference = 'Continue'
    git cat-file -e "$($previous.sha)^{commit}" 2>$null
    $known = $LASTEXITCODE -eq 0
    $ErrorActionPreference = 'Stop'
    if ($known) { $range = @("$($previous.sha)..HEAD") }
}
$notes = @(git log --merges --format=%s @range)
$notesSource = 'merge commits'
# Preferred: the bullets of the CHANGELOG.md section of this version (clean text for users).
$inSection = $false
$changelog = @(foreach ($line in Get-Content (Join-Path $repo 'CHANGELOG.md')) {
    if ($line -match '^## ') { $inSection = $line -match "^## $([regex]::Escape($version))(\s|$)"; continue }
    if ($inSection -and $line -match '^- (.+)$') { $Matches[1] -replace '`', '' }
})
if ($changelog.Count -gt 0) { $notes = $changelog; $notesSource = "CHANGELOG.md, section $version" }

# 3. The release build.
# The 3 programs must not hold the Windows user name of this PC: a panic place and a debug
# path hold the source path of each crate (the cargo registry, the checkout). Each path under
# the home folder of the user maps to a short fixed name, also the cargo home and the checkout.
# rustc uses the LAST prefix that matches, so the home folder comes first. The PDB path that the
# linker writes into each program is the file name only (/PDBALTPATH).
function Get-ReleaseRustFlags {
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
    $maps = [ordered]@{}
    foreach ($pair in @(@($env:USERPROFILE, '~'), @($cargoHome, 'cargo'), @($repo, 'fn8'))) {
        $long = [IO.Path]::GetFullPath($pair[0]).TrimEnd('\')
        $maps[$long] = $pair[1]
        # A C build can name a folder by its short 8.3 name (for example CARGO~1).
        $short = (New-Object -ComObject Scripting.FileSystemObject).GetFolder($long).ShortPath.TrimEnd('\')
        if ($short -ne $long) { $maps[$short] = $pair[1] }
    }
    $flags = @($maps.Keys | ForEach-Object { "--remap-path-prefix=$_=$($maps[$_])" })
    $flags += '-Clink-arg=/PDBALTPATH:%_PDB%'
    return $flags
}
# The C code of the crate aws-lc-sys holds its own source path (`__FILE__`) in each program:
# the compiler of Microsoft cuts the home folder of the user from it (/d1trimfile). The flag
# goes only to that crate (AWS_LC_SYS_CFLAGS), after the flags that the variable has now. The
# C build splits the variable at each space, so a home folder with a space gets no flag.
function Get-AwsLcCFlags {
    $home_ = [IO.Path]::GetFullPath($env:USERPROFILE).TrimEnd('\')
    if ($home_ -match '\s') {
        Write-Warning 'The home folder has a space: the programs keep the source paths of aws-lc-sys.'
        return $env:AWS_LC_SYS_CFLAGS
    }
    return (@($env:AWS_LC_SYS_CFLAGS, "/d1trimfile:$home_\") | Where-Object { $_ }) -join ' '
}
if (-not $DryRun) {
    # The variables RUSTFLAGS and CARGO_ENCODED_RUSTFLAGS replace the rustflags of the cargo
    # config: so the flags go into the variable that the build uses now, after its flags. With
    # no variable, they go in through --config, whose array joins the target rustflags of the
    # config files (the config has no build.rustflags, which target rustflags would replace).
    $releaseFlags = Get-ReleaseRustFlags
    $saved = @{
        RUSTFLAGS = $env:RUSTFLAGS; CARGO_ENCODED_RUSTFLAGS = $env:CARGO_ENCODED_RUSTFLAGS
        AWS_LC_SYS_CFLAGS = $env:AWS_LC_SYS_CFLAGS
    }
    $env:AWS_LC_SYS_CFLAGS = Get-AwsLcCFlags
    $configArgs = @()
    if ($env:CARGO_ENCODED_RUSTFLAGS) {
        $env:CARGO_ENCODED_RUSTFLAGS = (@($env:CARGO_ENCODED_RUSTFLAGS) + $releaseFlags) -join [char]0x1f
    } elseif ($env:RUSTFLAGS) {
        $env:CARGO_ENCODED_RUSTFLAGS = (@($env:RUSTFLAGS -split '\s+' | Where-Object { $_ }) + $releaseFlags) -join [char]0x1f
        $env:RUSTFLAGS = $null
    } else {
        if ((Get-Content (Join-Path $repo '.cargo\config.toml') -Raw) -match '(?ms)^\[build\][^\[]*^\s*rustflags') {
            throw 'build.rustflags in .cargo/config.toml: put the flags in target.x86_64-pc-windows-msvc.rustflags, which --config joins.'
        }
        if ($releaseFlags -match "'") { throw "A path of the build has a quote: $releaseFlags" }
        $list = ($releaseFlags | ForEach-Object { "'$_'" }) -join ', '
        $configArgs = @('--config', "target.x86_64-pc-windows-msvc.rustflags = [$list]")
    }
    try {
        Invoke-Checked 'cargo build (fn8, fn8-update)' { cargo build --release -p fn8 -p fn8-update @configArgs }
        # The app fn8-ui.exe: the crate fn8-app. A release build of GPUI compiles its shaders
        # with fxc.exe of the Windows SDK (GPUI_FXC_PATH when GPUI does not find it).
        Invoke-Checked 'cargo build (fn8-ui.exe)' { cargo build --release -p fn8-app @configArgs }
    } finally {
        $env:RUSTFLAGS = $saved.RUSTFLAGS
        $env:CARGO_ENCODED_RUSTFLAGS = $saved.CARGO_ENCODED_RUSTFLAGS
        $env:AWS_LC_SYS_CFLAGS = $saved.AWS_LC_SYS_CFLAGS
    }
}
if ($BuildOnly) {
    Write-Host "Built fn8.exe, fn8-update.exe and fn8-ui.exe in $(Join-Path $target 'release'). No package."
    return
}

# The FFmpeg DLLs: the bin folder next to the lib folder that .cargo/config.toml names.
$config = Get-Content (Join-Path $repo '.cargo\config.toml') -Raw
if ($config -notmatch "FFMPEG_LIBS_DIR\s*=\s*\{\s*value\s*=\s*'([^']+)'") { throw 'No FFMPEG_LIBS_DIR in .cargo/config.toml.' }
$ffmpegBin = Join-Path (Split-Path -Parent (Join-Path $repo $Matches[1])) 'bin'
$dlls = @(Get-ChildItem (Join-Path $ffmpegBin '*.dll'))
if ($dlls.Count -eq 0) { throw "No FFmpeg DLLs in $ffmpegBin. Run scripts/dev-setup.ps1." }

# The Smooth helper of fn8-export: fn8-ui.exe finds it next to itself.
$rife = Join-Path $repo '.dev\rife-ncnn-vulkan-20221029'
$rifeItems = @('rife-ncnn-vulkan.exe', 'vcomp140.dll', 'rife-v4.6', 'LICENSE-rife-ncnn-vulkan.txt')
foreach ($item in $rifeItems) {
    if (-not (Test-Path (Join-Path $rife $item))) { throw "No $item in $rife. Run scripts/dev-setup.ps1." }
}

# 4. The package folder. The manifest is written last, so the app never sees half a package.
$package = Join-Path $updates "$version+$sha"
if (Test-Path $package) { Remove-Item $package -Recurse -Force }
New-Item -ItemType Directory -Path $package | Out-Null
# The sherpa-onnx build script of fn8-subtitles copies its runtime next to fn8-ui.exe:
# fn8-ui.exe imports sherpa-onnx-c-api.dll, which imports onnxruntime.dll from the same
# folder (not the older onnxruntime.dll of Windows ML in System32).
foreach ($exe in 'fn8.exe', 'fn8-ui.exe', 'fn8-update.exe', 'sherpa-onnx-c-api.dll', 'onnxruntime.dll') {
    $built = Join-Path $target "release\$exe"
    if ($DryRun -and -not (Test-Path $built)) {
        Write-Host "Dry run: no $built, not copied."
        continue
    }
    Copy-Item $built $package
}
$dlls | Copy-Item -Destination $package
foreach ($item in $rifeItems) {
    Copy-Item (Join-Path $rife $item) $package -Recurse
}
# License texts (MIT OR Apache-2.0 for fn8, LGPL for FFmpeg) and the installer for a release zip.
foreach ($item in 'LICENSE-MIT', 'LICENSE-APACHE', 'THIRD-PARTY.md', 'licenses', 'scripts\install.cmd') {
    Copy-Item (Join-Path $repo $item) $package -Recurse
}

if ($DryRun) {
    Write-Host "Dry run package: $package"
    Get-ChildItem $package -Recurse -File | ForEach-Object { Write-Host "  $($_.FullName.Substring($package.Length + 1))" }
    return
}

$notesFile = Join-Path ([IO.Path]::GetTempPath()) "fn8-notes-$version.txt"
[IO.File]::WriteAllLines($notesFile, [string[]]$notes, (New-Object Text.UTF8Encoding $false))
$updater = Join-Path $package 'fn8-update.exe'
try {
    $code = Invoke-Updater $updater @('--pack', $package, '--version', $version, '--sha', $sha, '--notes-file', $notesFile, '--key', $Key, '--console')
} finally {
    Remove-Item $notesFile -ErrorAction SilentlyContinue
}
if ($code -ne 0) { throw "fn8-update --pack failed with exit code $code." }
Write-Host "Package: $package (signed)"
Write-Host "Notes: $($notes.Count) from $notesSource."

# 5. Optional: the first install, or a direct install while fn8 does not run.
if ($Install) {
    $code = Invoke-Updater $updater @('--install', $package, '--console')
    if ($code -ne 0) { throw "fn8-update --install failed with exit code $code." }
    Write-Host 'Installed. Start fn8 with the fn8 shortcut on the Desktop or in the Start menu.'
} else {
    Write-Host 'The open fn8 app shows "Update ready" within an hour, or at once after Check in Settings > App.'
}
