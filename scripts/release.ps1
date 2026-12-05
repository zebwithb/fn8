<#
.SYNOPSIS
Uploads the newest local package as a GitHub release (needs `gh`, logged in).

.DESCRIPTION
1. Takes the newest folder in %LOCALAPPDATA%\fn8\updates (made by scripts/publish.ps1).
2. Checks that its commit is on origin/main.
3. Zips it as fn8-<version>-windows-x64.zip and creates the release v<version> at that commit,
   with the merge-commit notes of the package.

.EXAMPLE
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/release.ps1
#>
# -NotesFile: a Markdown file with the release notes (for example a CHANGELOG section) instead of
# the merge-commit notes of the package.
param([string]$Repo = 'zebwithb/fn8', [string]$NotesFile)
$ErrorActionPreference = 'Stop'

$updates = Join-Path $env:LOCALAPPDATA 'fn8\updates'
$package = Get-ChildItem $updates -Directory | Where-Object { Test-Path (Join-Path $_.FullName 'manifest.json') } |
    Sort-Object { [version]($_.Name -split '\+')[0] } | Select-Object -Last 1
if (-not $package) { throw "No package in $updates. Run scripts/publish.ps1 first." }
$manifest = Get-Content (Join-Path $package.FullName 'manifest.json') -Raw | ConvertFrom-Json
$version = $manifest.version
$sha = $manifest.sha

git fetch --quiet origin main
if ($LASTEXITCODE -ne 0) { throw 'git fetch failed.' }
git merge-base --is-ancestor $sha origin/main
if ($LASTEXITCODE -ne 0) { throw "Commit $sha is not on origin/main. Push first." }
# The GitHub API accepts only a full commit hash as the release target.
$fullSha = (git rev-parse "$sha^{commit}").Trim()

$zip = Join-Path ([IO.Path]::GetTempPath()) "fn8-$version-windows-x64.zip"
if (Test-Path $zip) { Remove-Item $zip }
Compress-Archive -Path (Join-Path $package.FullName '*') -DestinationPath $zip

$notes = Join-Path ([IO.Path]::GetTempPath()) "fn8-$version-notes.md"
$lines = if ($NotesFile) {
    @(Get-Content $NotesFile)
} else {
    @($manifest.notes | ForEach-Object { '- ' + ($_ -replace '^Merge WP-[A-Z0-9]+:\s*', '') })
}
$lines += '', 'Install: unzip, run `install.cmd`. Not code-signed yet: SmartScreen > More info > Run anyway.'
[IO.File]::WriteAllLines($notes, [string[]]$lines, (New-Object Text.UTF8Encoding $false))

try {
    gh release create "v$version" $zip --repo $Repo --target $fullSha --title "fn8 $version" --notes-file $notes
    if ($LASTEXITCODE -ne 0) { throw 'gh release create failed.' }
} finally {
    Remove-Item $zip, $notes -ErrorAction SilentlyContinue
}
