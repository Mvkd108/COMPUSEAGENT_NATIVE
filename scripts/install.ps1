param(
    [switch]$FromSource,
    [string]$Version = "latest"
)

$ErrorActionPreference = "Stop"

$InstallDir = Join-Path $env:LOCALAPPDATA "compuse\bin"
New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
$TargetExe = Join-Path $InstallDir "compuse.exe"

if ($FromSource) {
    Write-Host "Building compuse from source..."
    cargo build --release -p compuse-cli --locked
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build failed"
    }
    Copy-Item -Force "target\release\compuse.exe" $TargetExe
} else {
    $Repo = "Mvkd108/COMPUSEAGENT_NATIVE"
    $Asset = "compuse-windows-x86_64.zip"
    if ($Version -eq "latest") {
        $Url = "https://github.com/$Repo/releases/latest/download/$Asset"
    } else {
        $Url = "https://github.com/$Repo/releases/download/$Version/$Asset"
    }
    $TempZip = Join-Path $env:TEMP "compuse-install.zip"
    $TempDir = Join-Path $env:TEMP "compuse-install-extract"
    Remove-Item -Force -ErrorAction SilentlyContinue $TempZip
    Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $TempDir
    Write-Host "Downloading $Url..."
    Invoke-WebRequest -Uri $Url -OutFile $TempZip
    Expand-Archive -Path $TempZip -DestinationPath $TempDir -Force
    $Extracted = Join-Path $TempDir "compuse.exe"
    if (-not (Test-Path $Extracted)) {
        throw "compuse.exe not found in archive"
    }
    Copy-Item -Force $Extracted $TargetExe
    Remove-Item -Force -ErrorAction SilentlyContinue $TempZip
    Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $TempDir
}

$UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
$Parts = @()
if ($UserPath) {
    $Parts = $UserPath.Split(";") | Where-Object { $_ -and $_.Trim() -ne "" }
}
if (-not ($Parts -contains $InstallDir)) {
    $NewPath = (@($Parts) + $InstallDir) -join ";"
    [Environment]::SetEnvironmentVariable("Path", $NewPath, "User")
    $env:Path = "$InstallDir;$env:Path"
    Write-Host "Added $InstallDir to user PATH."
}

Write-Host "Installed $TargetExe"
& $TargetExe setup
