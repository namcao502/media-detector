# Installs or updates Media Detector for the current user, without administrator rights:
#
#   irm https://github.com/namcao502/media-detector/releases/latest/download/install.ps1 | iex
#
# Settings and downloads survive an update. Remove it from Windows Settings > Apps.
param(
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA 'Programs\MediaDetector'),
    [string]$AppUrl = 'https://github.com/namcao502/media-detector/releases/latest/download',
    [string]$YtDlpUrl = 'https://github.com/yt-dlp/yt-dlp/releases/latest/download'
)

# A function, so nothing set here leaks into the shell that ran `iex`.
function Install-MediaDetector {
    param([string]$InstallDir, [string]$AppUrl, [string]$YtDlpUrl)

    $ErrorActionPreference = 'Stop'
    # The progress bar makes Windows PowerShell download many times slower.
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol =
        [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    # Downloads a file and checks it against its line in a published checksum list.
    function Get-CheckedFile([string]$BaseUrl, [string]$Name, [string]$Sums, [string]$Folder) {
        $file = Join-Path $Folder $Name
        $list = Join-Path $Folder $Sums
        Invoke-WebRequest "$BaseUrl/$Name" -OutFile $file -UseBasicParsing
        Invoke-WebRequest "$BaseUrl/$Sums" -OutFile $list -UseBasicParsing
        $wanted = Get-Content $list |
            Where-Object { ($_ -split '\s+', 2)[1] -eq $Name } |
            ForEach-Object { ($_ -split '\s+', 2)[0] } |
            Select-Object -First 1
        if (-not $wanted) { throw "$Sums has no checksum for $Name" }
        if ((Get-FileHash $file -Algorithm SHA256).Hash -ne $wanted) {
            throw "$Name is damaged or was changed: its checksum does not match"
        }
        $file
    }

    if (-not [Environment]::Is64BitOperatingSystem) { throw 'Media Detector needs 64-bit Windows.' }
    $exe = Join-Path $InstallDir 'MediaDetector.exe'
    if (Get-Process MediaDetector -ErrorAction SilentlyContinue | Where-Object Path -eq $exe) {
        throw 'Media Detector is open. Close it, then run this again.'
    }

    $temp = Join-Path ([IO.Path]::GetTempPath()) "MediaDetector-$([Guid]::NewGuid())"
    New-Item -ItemType Directory $temp | Out-Null
    try {
        Write-Host 'Downloading Media Detector...'
        $zip = Get-CheckedFile $AppUrl 'MediaDetector-win-x64.zip' 'SHA256SUMS' $temp
        $unpacked = Join-Path $temp 'app'
        Expand-Archive $zip $unpacked
        New-Item -ItemType Directory -Force $InstallDir | Out-Null
        foreach ($name in 'MediaDetector.exe', 'uninstall.ps1') {
            Copy-Item (Join-Path $unpacked $name) $InstallDir -Force
        }

        # An existing one is kept: the app updates it by itself.
        $vendor = Join-Path $InstallDir 'vendor'
        if (-not (Test-Path (Join-Path $vendor 'yt-dlp.exe'))) {
            Write-Host 'Downloading yt-dlp...'
            try {
                $ytdlp = Get-CheckedFile $YtDlpUrl 'yt-dlp.exe' 'SHA2-256SUMS' $temp
                New-Item -ItemType Directory -Force $vendor | Out-Null
                Copy-Item $ytdlp $vendor
            }
            catch {
                Write-Warning "yt-dlp: $($_.Exception.Message) Use the Install button in the app instead."
            }
        }
    }
    finally {
        Remove-Item $temp -Recurse -Force -ErrorAction SilentlyContinue
    }

    $link = Join-Path ([Environment]::GetFolderPath('Programs')) 'Media Detector.lnk'
    $shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut($link)
    $shortcut.TargetPath = $exe
    $shortcut.WorkingDirectory = $InstallDir
    $shortcut.Save()

    $key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\MediaDetector'
    New-Item $key -Force | Out-Null
    $uninstall = Join-Path $InstallDir 'uninstall.ps1'
    $values = @{
        DisplayName     = 'Media Detector'
        DisplayVersion  = (Get-Item $exe).VersionInfo.ProductVersion
        DisplayIcon     = $exe
        InstallLocation = $InstallDir
        UninstallString = "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$uninstall`""
    }
    foreach ($name in $values.Keys) { Set-ItemProperty $key $name $values[$name] }
    foreach ($name in 'NoModify', 'NoRepair') { Set-ItemProperty $key $name 1 -Type DWord }

    Write-Host "Installed in $InstallDir"
    Write-Host 'Open "Media Detector" from the Start menu.'
}

Install-MediaDetector -InstallDir $InstallDir -AppUrl $AppUrl -YtDlpUrl $YtDlpUrl
