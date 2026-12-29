# Installed beside the app and started from Windows Settings > Apps.
# Removes the app, its settings and yt-dlp; downloaded music and videos stay.
$ErrorActionPreference = 'Stop'
$exe = Join-Path $PSScriptRoot 'MediaDetector.exe'
# Without this check, a copy run from anywhere else would delete that folder's data.
if (-not (Test-Path $exe)) { throw "Media Detector is not installed in $PSScriptRoot" }
if (Get-Process MediaDetector -ErrorAction SilentlyContinue | Where-Object Path -eq $exe) {
    Write-Host 'Media Detector is open. Close it, then uninstall again.'
    Start-Sleep -Seconds 5
    exit 1
}

$link = Join-Path ([Environment]::GetFolderPath('Programs')) 'Media Detector.lnk'
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\MediaDetector'
# Named one by one: the user may have put files of their own in this folder.
$parts = 'MediaDetector.exe', 'data', 'vendor', 'uninstall.ps1' | ForEach-Object { Join-Path $PSScriptRoot $_ }
foreach ($path in @($parts) + $link + $key) {
    if (Test-Path $path) { Remove-Item $path -Recurse -Force }
}
Set-Location $env:TEMP
if (-not (Get-ChildItem $PSScriptRoot -Force)) { Remove-Item $PSScriptRoot }
Write-Host 'Media Detector was removed.'
