param(
    [Parameter(Mandatory = $true)]
    [string]$Version,
    [Parameter(Mandatory = $true)]
    [string]$WixBin,
    [string]$BinaryPath = "target/release/compuse.exe",
    [string]$OutputDir = "target/windows-release"
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
if ($Version -cnotmatch '^v?(0|[1-9][0-9]{0,2})\.(0|[1-9][0-9]{0,2})\.(0|[1-9][0-9]{0,4})$' -or
    [int]$Matches[1] -gt 255 -or [int]$Matches[2] -gt 255 -or [int]$Matches[3] -gt 65535) {
    throw "MSI packaging requires a release version in MAJOR.MINOR.PATCH form"
}
$ProductVersion = $Version.TrimStart('v')
$Executable = (Resolve-Path -LiteralPath $BinaryPath).Path
$WixBin = (Resolve-Path -LiteralPath $WixBin).Path
$Output = (New-Item -ItemType Directory -Force -Path $OutputDir).FullName
$Work = Join-Path $Output ("stage-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $Work | Out-Null
try {
    $ArchiveDir = Join-Path $Work "zip"
    New-Item -ItemType Directory -Path $ArchiveDir | Out-Null
    Copy-Item -LiteralPath $Executable -Destination (Join-Path $ArchiveDir "compuse.exe")
    Copy-Item -LiteralPath (Join-Path $Root "README.md"), (Join-Path $Root "scripts/install.ps1") -Destination $ArchiveDir
    $Zip = "compuse-windows-x86_64.zip"
    $Msi = "compuse-windows-x86_64.msi"
    Compress-Archive -Path (Join-Path $ArchiveDir "*") -DestinationPath (Join-Path $Work $Zip)
    $Object = Join-Path $Work "compuse.wixobj"
    & (Join-Path $WixBin "candle.exe") -nologo -arch x64 -wx "-dProductVersion=$ProductVersion" "-dCompuseExe=$Executable" -out $Object (Join-Path $Root "packaging/compuse.wxs")
    if ($LASTEXITCODE -ne 0) { throw "WiX candle failed ($LASTEXITCODE)" }
    & (Join-Path $WixBin "light.exe") -nologo -wx -sice:ICE91 -out (Join-Path $Work $Msi) $Object
    if ($LASTEXITCODE -ne 0) { throw "WiX light failed ($LASTEXITCODE)" }
    $Checksums = foreach ($Asset in @($Zip, $Msi)) {
        $Digest = (Get-FileHash -LiteralPath (Join-Path $Work $Asset) -Algorithm SHA256).Hash.ToLowerInvariant()
        "$Digest  $Asset"
    }
    $Manifest = ($Checksums -join "`n") + "`n"
    [System.IO.File]::WriteAllText((Join-Path $Work "SHA256SUMS"), $Manifest, [Text.Encoding]::ASCII)
    foreach ($Asset in @($Zip, $Msi, "SHA256SUMS")) {
        Move-Item -Force -LiteralPath (Join-Path $Work $Asset) -Destination $Output
    }
} finally {
    Remove-Item -Recurse -Force -LiteralPath $Work
}
