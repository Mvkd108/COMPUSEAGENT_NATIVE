#requires -Version 7.0
[CmdletBinding()]
param(
    [switch]$Paused,
    [string]$DataDir = "",
    [string[]]$Allow = @(),
    [string[]]$Exclude = @(),
    [switch]$NoBuild
)

$ErrorActionPreference = "Stop"
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Set-Location $repoRoot

$dotnet = Join-Path $env:LOCALAPPDATA "Microsoft\dotnet\dotnet.exe"
if (-not (Test-Path -LiteralPath $dotnet)) {
    $dotnet = "dotnet"
}

$exePath = Join-Path $repoRoot "src\Compuse.Cli\bin\Release\net10.0-windows\compuse.exe"
if (-not $NoBuild -or -not (Test-Path -LiteralPath $exePath)) {
    & $dotnet build .\src\Compuse.Cli\Compuse.Cli.csproj --configuration Release --no-restore --verbosity minimal
    if ($LASTEXITCODE -ne 0) {
        exit $LASTEXITCODE
    }
}

$launchArgs = [System.Collections.Generic.List[string]]::new()
$launchArgs.Add("launch")
$launchArgs.Add("--enable")
if ($Paused) {
    $launchArgs.Add("--pause")
}
if (-not [string]::IsNullOrWhiteSpace($DataDir)) {
    $launchArgs.Add("--data-dir")
    $launchArgs.Add($DataDir)
}
foreach ($proc in $Allow) {
    $launchArgs.Add("--allow")
    $launchArgs.Add($proc)
}
foreach ($proc in $Exclude) {
    $launchArgs.Add("--exclude")
    $launchArgs.Add($proc)
}

& $exePath @launchArgs
exit $LASTEXITCODE
