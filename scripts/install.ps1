$ErrorActionPreference = "Stop"

$Repo = "quickagent-lab/quickoffice"
$BinName = "quickoffice"
$Target = "x86_64-pc-windows-msvc"
$InstallDir = if ($env:QUICKOFFICE_INSTALL_DIR) { $env:QUICKOFFICE_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA "quickoffice\bin" }
$Tag = if ($env:QUICKOFFICE_VERSION) { $env:QUICKOFFICE_VERSION } else { "latest" }

$Url = if ($Tag -eq "latest") {
    "https://github.com/$Repo/releases/latest/download/$BinName-$Target.zip"
} else {
    "https://github.com/$Repo/releases/download/$Tag/$BinName-$Target.zip"
}

$TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("quickoffice-install-" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $TmpDir | Out-Null
try {
    $ZipPath = Join-Path $TmpDir "$BinName.zip"
    Write-Host "Downloading $BinName for $Target..."
    Invoke-WebRequest -Uri $Url -OutFile $ZipPath
    Expand-Archive -Path $ZipPath -DestinationPath $TmpDir -Force
    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
    Copy-Item -Path (Join-Path $TmpDir "$BinName.exe") -Destination (Join-Path $InstallDir "$BinName.exe") -Force
    Write-Host "Installed $BinName.exe -> $InstallDir"

    $UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
    if (-not ($UserPath -split ";" | Where-Object { $_ -eq $InstallDir })) {
        [Environment]::SetEnvironmentVariable("Path", "$UserPath;$InstallDir", "User")
        Write-Host "Added $InstallDir to User PATH. Restart your terminal to use `quickoffice`."
    }
} finally {
    Remove-Item -Recurse -Force $TmpDir -ErrorAction SilentlyContinue
}
