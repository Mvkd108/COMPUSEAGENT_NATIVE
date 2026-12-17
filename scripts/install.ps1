param(
    [switch]$FromSource,
    [string]$Version = "latest",
    [switch]$VerifyOnly
)

$ErrorActionPreference = "Stop"

$InstallDir = Join-Path $env:LOCALAPPDATA "compuse\bin"
$TargetExe = Join-Path $InstallDir "compuse.exe"

if ($FromSource) {
    if ($VerifyOnly) {
        throw "-VerifyOnly requires a release archive"
    }
    Write-Host "Building compuse from source..."
    cargo build --release -p compuse-cli --locked
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build failed"
    }
    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
    Copy-Item -Force "target\release\compuse.exe" $TargetExe
} else {
    $Repo = "Mvkd108/COMPUSEAGENT_NATIVE"
    $Asset = "compuse-windows-x86_64.zip"
    if ($Version -eq "latest") {
        $BaseUrl = "https://github.com/$Repo/releases/latest/download"
    } else {
        $EncodedVersion = [uri]::EscapeDataString($Version)
        $BaseUrl = "https://github.com/$Repo/releases/download/$EncodedVersion"
    }
    $TempDir = Join-Path $env:TEMP ("compuse-install-" + [guid]::NewGuid().ToString("N"))
    New-Item -ItemType Directory -Path $TempDir | Out-Null
    try {
        $TempZip = Join-Path $TempDir $Asset
        $Manifest = Join-Path $TempDir "SHA256SUMS"
        try {
            Invoke-WebRequest -UseBasicParsing -Uri "$BaseUrl/SHA256SUMS" -OutFile $Manifest
        } catch {
            if (-not $_.Exception.Response -or [int]$_.Exception.Response.StatusCode -ne 404) {
                throw
            }
            Invoke-WebRequest -UseBasicParsing -Uri "$BaseUrl/SHA256SUMS.txt" -OutFile $Manifest
        }
        $Pattern = '^(?<hash>[0-9a-fA-F]{64}) [ *]' + [regex]::Escape($Asset) + '$'
        $Entries = @(Get-Content -LiteralPath $Manifest | ForEach-Object {
            if ($_ -cmatch $Pattern) {
                $Matches.hash
            }
        })
        if ($Entries.Count -ne 1) {
            throw "Expected exactly one SHA256SUMS entry for $Asset"
        }
        Write-Host "Downloading $BaseUrl/$Asset..."
        Invoke-WebRequest -UseBasicParsing -Uri "$BaseUrl/$Asset" -OutFile $TempZip
        $Digest = (Get-FileHash -LiteralPath $TempZip -Algorithm SHA256).Hash
        if ($Digest -ne $Entries[0]) {
            throw "SHA256 mismatch for $Asset"
        }
        Write-Host "SHA256 verified: $Asset"
        if ($VerifyOnly) {
            return
        }
        $ExtractDir = Join-Path $TempDir "extract"
        Expand-Archive -LiteralPath $TempZip -DestinationPath $ExtractDir
        $Extracted = Join-Path $ExtractDir "compuse.exe"
        if (-not (Test-Path -LiteralPath $Extracted -PathType Leaf)) {
            throw "compuse.exe not found in archive"
        }
        New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
        Copy-Item -Force -LiteralPath $Extracted -Destination $TargetExe
    } finally {
        Remove-Item -Recurse -Force -LiteralPath $TempDir
    }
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
