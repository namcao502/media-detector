<#
.SYNOPSIS
Builds the release app into a folder that runs on any 64-bit Windows 10 or 11.

.PARAMETER OutputDir
Where the app goes. Files already there that are not part of the app are kept.

.PARAMETER NoVendor
Leaves yt-dlp.exe out; the app then offers to install it.
#>
[CmdletBinding()]
param(
    [string]$OutputDir,
    [switch]$NoVendor
)

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
if (-not $OutputDir) { $OutputDir = Join-Path $repo 'publish' }
$OutputDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDir)

# From the repo root, so that .cargo/config.toml applies.
Push-Location $repo
try {
    # Panic messages hold source paths, which would put the builder's user name into the exe.
    # Added to the flags in .cargo/config.toml, not in place of them.
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
    $remap = "target.x86_64-pc-windows-msvc.rustflags=['--remap-path-prefix=$cargoHome=cargo']"
    cargo build --release --locked --config $remap -p media-app --bin MediaDetector
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed with exit code $LASTEXITCODE" }
}
finally {
    Pop-Location
}

New-Item -ItemType Directory -Force $OutputDir | Out-Null
Copy-Item (Join-Path $repo 'target\release\MediaDetector.exe') $OutputDir -Force

$ytdlp = Join-Path $repo 'vendor\yt-dlp.exe'
if ($NoVendor) {
    Write-Host 'yt-dlp.exe left out (-NoVendor).'
}
elseif (Test-Path $ytdlp) {
    $vendor = Join-Path $OutputDir 'vendor'
    New-Item -ItemType Directory -Force $vendor | Out-Null
    Copy-Item $ytdlp $vendor -Force
}
else {
    Write-Warning 'vendor\yt-dlp.exe not found; the published app will offer to install it.'
}

Write-Host "Published to $OutputDir"
