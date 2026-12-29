<#
.SYNOPSIS
Builds the files a GitHub release needs, so that scripts/install.ps1 can install the app from it.
Uploads nothing.
#>
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$assets = Join-Path $repo 'target\release-assets'
$app = Join-Path $repo 'target\release-app'
foreach ($dir in $assets, $app) {
    if (Test-Path $dir) { Remove-Item $dir -Recurse -Force }
    New-Item -ItemType Directory $dir | Out-Null
}

# The installer gets yt-dlp from its own project: always the newest, and not ours to redistribute.
& (Join-Path $PSScriptRoot 'publish.ps1') -OutputDir $app -NoVendor
Copy-Item (Join-Path $PSScriptRoot 'uninstall.ps1') $app

$zip = Join-Path $assets 'MediaDetector-win-x64.zip'
Compress-Archive (Join-Path $app '*') $zip
$hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLowerInvariant()
Set-Content (Join-Path $assets 'SHA256SUMS') "$hash  $(Split-Path -Leaf $zip)" -Encoding ascii
Copy-Item (Join-Path $PSScriptRoot 'install.ps1') $assets

Write-Host "Release files are in ${assets}:"
Get-ChildItem $assets | ForEach-Object { Write-Host "  $($_.Name)  $($_.Length) bytes" }
