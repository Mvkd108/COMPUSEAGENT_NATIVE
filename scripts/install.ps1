param(
    [switch]$FromSource,
    [string]$Version = "latest",
    [switch]$VerifyOnly
)

$ErrorActionPreference = "Stop"

function Set-CompusePathFirst($PathValue, $ScriptDir, $MsiDir) {
    $Parts = @(([string]$PathValue).Split(";") | Where-Object {
        $Dir = [Environment]::ExpandEnvironmentVariables($_.Trim().Trim('"')).TrimEnd('\', '/')
        $Dir -and $Dir -notin @($ScriptDir, $MsiDir)
    })
    (@($ScriptDir) + $Parts) -join ";"
}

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
        $Hasher = [System.Security.Cryptography.SHA256]::Create()
        try {
            $Stream = [System.IO.File]::OpenRead($TempZip)
            try {
                $Digest = ([BitConverter]::ToString($Hasher.ComputeHash($Stream)) -replace "-", "")
            } finally {
                $Stream.Dispose()
            }
        } finally {
            $Hasher.Dispose()
        }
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

function Update-CompuseUserPath($Key, $ScriptDir, $MsiDir) {
    $UserPath = $Key.GetValue("Path", "", [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
    $NewPath = Set-CompusePathFirst $UserPath $ScriptDir $MsiDir
    if ($NewPath -cne $UserPath) {
        $Key.SetValue("Path", $NewPath, [Microsoft.Win32.RegistryValueKind]::ExpandString)
        return $true
    }
    return $false
}

$MsiDir = Join-Path $env:LOCALAPPDATA "CompuseAgent"
$EnvironmentKey = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("Environment")
try {
    $PathChanged = Update-CompuseUserPath $EnvironmentKey $InstallDir $MsiDir
} finally {
    $EnvironmentKey.Dispose()
}
if ($PathChanged) {
    Add-Type -Namespace Compuse -Name EnvironmentChange -MemberDefinition @'
[System.Runtime.InteropServices.DllImport("user32.dll", CharSet = System.Runtime.InteropServices.CharSet.Unicode)]
public static extern IntPtr SendMessageTimeout(IntPtr window, uint message, UIntPtr wParam, string lParam, uint flags, uint timeout, out UIntPtr result);
'@
    $Result = [UIntPtr]::Zero
    [void][Compuse.EnvironmentChange]::SendMessageTimeout([IntPtr]0xffff, 0x1a, [UIntPtr]::Zero, "Environment", 2, 1000, [ref]$Result)
    Write-Host "Moved $InstallDir to the front of user PATH."
}
$env:Path = Set-CompusePathFirst $env:Path $InstallDir $MsiDir

Write-Host "Installed $TargetExe"
& $TargetExe setup
