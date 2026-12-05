<#
.SYNOPSIS
Uploads the newest signed local package as a GitHub release (needs `gh`, logged in).

.DESCRIPTION
1. Takes the newest package in %LOCALAPPDATA%\fn8\updates (made by scripts/publish.ps1),
   or -Package, and checks its signature and files with its fn8-update.exe --verify.
2. Checks that its commit is on origin/main.
3. Writes the release assets into one folder:
   - manifest.json and manifest.sig (the installed app and fn8-setup.exe read them),
   - fn8-setup.exe (target\release, built by scripts/publish.ps1),
   - fn8-<version>-windows-x64.zip (the full package with install.cmd),
   - each package file as an asset named by its SHA-256 (content-addressed, so folders
     flatten safely and the app downloads only the files that changed).
4. Creates the release v<version> at that commit with concise notes from the manifest.

-DryRun stops after step 3 (no git, no gh) and lists the assets.

.EXAMPLE
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/release.ps1
#>
# -NotesFile: a Markdown file with the release notes (for example a CHANGELOG section) instead of
# the merge-commit notes of the package. -OutDir: the asset folder (default: a temp folder).
param(
    [string]$Repo = 'zebwithb/fn8',
    [string]$NotesFile,
    [string]$Package,
    [string]$Setup,
    [string]$OutDir,
    [switch]$DryRun
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$repoRoot = Split-Path -Parent $PSScriptRoot

if (-not $Package) {
    $updates = if ($env:FN8_UPDATES_DIR) { $env:FN8_UPDATES_DIR } else { Join-Path $env:LOCALAPPDATA 'fn8\updates' }
    $newest = Get-ChildItem $updates -Directory | Where-Object { Test-Path (Join-Path $_.FullName 'manifest.json') } |
        Sort-Object { [version]($_.Name -split '\+')[0] } | Select-Object -Last 1
    if (-not $newest) { throw "No package in $updates. Run scripts/publish.ps1 first." }
    $Package = $newest.FullName
}
$Package = (Resolve-Path $Package).Path
$manifestPath = Join-Path $Package 'manifest.json'
$manifest = Get-Content $manifestPath -Raw | ConvertFrom-Json
$version = $manifest.version
$sha = $manifest.sha
Write-Host "fn8 $version ($sha) from $Package"

# 1. The signature and each file, checked by the updater of the package.
if (-not (Test-Path (Join-Path $Package 'manifest.sig'))) { throw "$Package has no manifest.sig. Publish it with a release key." }
$verify = Start-Process -FilePath (Join-Path $Package 'fn8-update.exe') -ArgumentList "--verify `"$Package`"" -Wait -NoNewWindow -PassThru
if ($verify.ExitCode -ne 0) { throw "fn8-update --verify failed with exit code $($verify.ExitCode)." }

# 2. The commit.
if (-not $DryRun) {
    git fetch --quiet origin main
    if ($LASTEXITCODE -ne 0) { throw 'git fetch failed.' }
    git merge-base --is-ancestor $sha origin/main
    if ($LASTEXITCODE -ne 0) { throw "Commit $sha is not on origin/main. Push first." }
    # The GitHub API accepts only a full commit hash as the release target.
    $fullSha = (git rev-parse "$sha^{commit}").Trim()
}

# 3. The assets.
if (-not $OutDir) { $OutDir = Join-Path ([IO.Path]::GetTempPath()) "fn8-release-$version" }
if (Test-Path $OutDir) { Remove-Item $OutDir -Recurse -Force }
New-Item -ItemType Directory -Path $OutDir | Out-Null
Copy-Item $manifestPath, (Join-Path $Package 'manifest.sig') $OutDir

if (-not $Setup) {
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $repoRoot 'target' }
    $Setup = Join-Path $target 'release\fn8-setup.exe'
}
if (Test-Path $Setup) {
    Copy-Item $Setup (Join-Path $OutDir 'fn8-setup.exe')
} elseif ($DryRun) {
    Write-Host "Dry run: no $Setup, fn8-setup.exe is left out."
} else {
    throw "No $Setup. Run scripts/publish.ps1 (it builds fn8-setup.exe)."
}

$zip = Join-Path $OutDir "fn8-$version-windows-x64.zip"
Compress-Archive -Path (Join-Path $Package '*') -DestinationPath $zip

foreach ($file in $manifest.files) {
    $asset = Join-Path $OutDir $file.sha256.ToLowerInvariant()
    if (-not (Test-Path $asset)) {
        Copy-Item (Join-Path $Package ($file.path -replace '/', '\')) $asset
    }
}

$assets = @(Get-ChildItem $OutDir -File | Sort-Object Name)
$total = ($assets | Measure-Object Length -Sum).Sum
Write-Host "Assets: $($assets.Count) files, $([math]::Round($total / 1MB, 1)) MiB in $OutDir"
foreach ($a in $assets) { Write-Host ("  {0,-70} {1,12:N0}" -f $a.Name, $a.Length) }

# 4. The notes: concise.
$lines = @(if ($NotesFile) {
    Get-Content $NotesFile
} else {
    $manifest.notes | ForEach-Object { '- ' + ($_ -replace '^Merge WP-[A-Z0-9]+:\s*', '') }
})
if ($lines.Count -gt 0) { $lines += '' }
$lines += 'Install: download `fn8-setup.exe` and run it. Or unzip the zip and run `install.cmd`.', 'Not code-signed yet: SmartScreen > More info > Run anyway. Updates are signed (Ed25519).'
$notes = Join-Path ([IO.Path]::GetTempPath()) "fn8-$version-notes.md"
[IO.File]::WriteAllLines($notes, [string[]]$lines, (New-Object Text.UTF8Encoding $false))

if ($DryRun) {
    Write-Host 'Dry run: no release. Notes:'
    Get-Content $notes | ForEach-Object { Write-Host "  $_" }
    Remove-Item $notes
    return
}

try {
    gh release create "v$version" @($assets.FullName) --repo $Repo --target $fullSha --title "fn8 $version" --notes-file $notes
    if ($LASTEXITCODE -ne 0) { throw 'gh release create failed.' }
} finally {
    Remove-Item $OutDir -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item $notes -ErrorAction SilentlyContinue
}
