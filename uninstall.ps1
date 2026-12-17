#Requires -Version 5.1
[CmdletBinding()]
param(
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA 'fontly'),
    # Settings are kept unless this is given.
    [switch]$DeleteData
)

$ErrorActionPreference = 'Stop'

Get-Process fontly -ErrorAction SilentlyContinue | Stop-Process -Force
# Windows keeps the exe locked until the process has left the list.
for ($i = 0; $i -lt 100 -and (Get-Process fontly -ErrorAction SilentlyContinue); $i++) {
    Start-Sleep -Milliseconds 50
}

Remove-Item (Join-Path $InstallDir 'fontly.exe') -Force -ErrorAction SilentlyContinue
Remove-Item (Join-Path ([Environment]::GetFolderPath('Programs')) 'Fontly.lnk') -Force -ErrorAction SilentlyContinue
if ((Test-Path $InstallDir) -and -not (Get-ChildItem $InstallDir -Force)) {
    Remove-Item $InstallDir
}

$dataDir = Join-Path $env:USERPROFILE '.config\aea\.fontly'
if ($DeleteData) {
    Remove-Item -Recurse -Force $dataDir -ErrorAction SilentlyContinue
} elseif (Test-Path $dataDir) {
    Write-Host "Settings kept in $dataDir. Run again with -DeleteData to delete them."
}

Write-Host 'Fontly removed. Installed fonts and default font settings were left as they are.'
