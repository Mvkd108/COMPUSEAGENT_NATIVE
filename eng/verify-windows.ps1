#requires -Version 7.0
<#
.SYNOPSIS
    M013-style Windows qualification harness for CompuseAgent Native.

.DESCRIPTION
    Reproduces the complete local verification sequence on Windows:
      * resolves %LOCALAPPDATA%\Microsoft\dotnet\dotnet.exe and confirms the
        pinned SDK from global.json (no roll-forward);
      * locked restore (unless -SkipRestore);
      * Release build with zero warnings;
      * the full test suite with per-project passed/failed/skipped totals;
      * formatting verification (dotnet format --verify-no-changes);
      * git diff --check;
      * an explicit REAL-DRIVER lane report:
          - when COMPUSE_CUA_DRIVER_EXE points at an existing cua-driver.exe the
            driver-gated tests run as part of the suite and their results are
            part of the totals;
          - when the driver is unavailable the lane is reported as SKIPPED --
            never as a pass.

    The harness never downloads or updates the Cua Driver, never launches
    Notepad, never touches user documents, and never accesses a signed-in
    browser profile. Real GUI qualification remains an interactive/manual lane.

.EXAMPLE
    .\eng\verify-windows.ps1
    .\eng\verify-windows.ps1 -SkipRestore
    $env:COMPUSE_CUA_DRIVER_EXE = "C:\tools\cua-driver\cua-driver.exe"; .\eng\verify-windows.ps1
#>
[CmdletBinding()]
param(
    [string]$Configuration = "Release",
    [switch]$SkipRestore
)

$ErrorActionPreference = "Stop"
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Set-Location $repoRoot

$passing = $true
$failedSteps = [System.Collections.Generic.List[string]]::new()

function Write-Step($message) {
    Write-Host ""
    Write-Host "=================================================="
    Write-Host "  $message"
    Write-Host "=================================================="
}

function Invoke-FailStep([string]$step, [string]$detail) {
    $script:passing = $false
    $script:failedSteps.Add($step)
    Write-Host "[FAIL] $step - $detail" -ForegroundColor Red
}

# ---------------------------------------------------------------- SDK resolution
Write-Step "SDK resolution"
# Primary location: the repository-pinned user-local SDK. On hosted runners
# actions/setup-dotnet installs to the runner tool cache and puts `dotnet` on
# PATH, so fall back to PATH only when the user-local path is absent; the
# global.json version check below still enforces the exact pinned SDK.
$dotnet = Join-Path $env:LOCALAPPDATA "Microsoft\dotnet\dotnet.exe"
if (-not (Test-Path -LiteralPath $dotnet)) {
    $dotnetCommand = Get-Command dotnet -ErrorAction SilentlyContinue
    if ($null -ne $dotnetCommand -and -not [string]::IsNullOrWhiteSpace($dotnetCommand.Source) -and (Test-Path -LiteralPath $dotnetCommand.Source)) {
        $dotnet = $dotnetCommand.Source
    }
    else {
        Write-Host "[FAIL] %LOCALAPPDATA%\Microsoft\dotnet\dotnet.exe was not found and no `dotnet` is on PATH." -ForegroundColor Red
        exit 1
    }
}
Write-Host "dotnet: $dotnet"

$globalJson = Get-Content -Raw -LiteralPath (Join-Path $repoRoot "global.json") | ConvertFrom-Json
$expectedSdk = [string]$globalJson.sdk.version
$actualVersion = (& $dotnet --version).Trim()
if ($actualVersion -ne $expectedSdk) {
    Write-Host "[FAIL] SDK mismatch: expected $expectedSdk (global.json) but dotnet reports $actualVersion." -ForegroundColor Red
    exit 1
}
Write-Host "SDK $actualVersion matches global.json ($expectedSdk)."

# ---------------------------------------------------------------- locked restore
if ($SkipRestore) {
    Write-Host "Skipping restore (-SkipRestore)."
}
else {
    Write-Step "Locked restore"
    & $dotnet restore .\CompuseAgent.Native.slnx --locked-mode --verbosity minimal
    if ($LASTEXITCODE -ne 0) {
        Invoke-FailStep "restore" "locked restore failed with exit code $LASTEXITCODE"
    }
}

# ---------------------------------------------------------------- Release build (zero warnings)
Write-Step "Release build"
$buildOutput = & $dotnet build .\CompuseAgent.Native.slnx --configuration $Configuration --no-restore 2>&1
$buildExit = $LASTEXITCODE
$buildOutput | Write-Host
if ($buildExit -ne 0) {
    Invoke-FailStep "build" "Release build failed with exit code $buildExit"
}
else {
    # The build prints a summary like "0 Warning(s)"; parse the last occurrence
    # so a nonzero warning count (or any analyzer warning) fails the gate.
    $warningSummary = ($buildOutput | Select-String -Pattern '(\d+)\s+Warning\(s\)' | Select-Object -Last 1)
    $warningCount = if ($warningSummary -and $warningSummary.Matches[0].Groups[1].Value) {
        [int]$warningSummary.Matches[0].Groups[1].Value
    }
    else {
        -1
    }
    if ($warningCount -ne 0) {
        Invoke-FailStep "build" "Release build reported $warningCount warning(s); zero warnings are required."
    }
}

# ---------------------------------------------------------------- full test suite
Write-Step "Full test suite"
$testOutput = & $dotnet test .\CompuseAgent.Native.slnx --configuration $Configuration --no-build --no-restore --logger "console;verbosity=minimal" 2>&1
$testExit = $LASTEXITCODE

$pattern = 'Failed:\s*(\d+),\s*Passed:\s*(\d+),\s*Skipped:\s*(\d+),\s*Total:\s*(\d+)'
$totalFailed = 0
$totalPassed = 0
$totalSkipped = 0
$totalAll = 0
foreach ($line in $testOutput) {
    if ($line -match $pattern) {
        $totalFailed += [int]$matches[1]
        $totalPassed += [int]$matches[2]
        $totalSkipped += [int]$matches[3]
        $totalAll += [int]$matches[4]
    }
}

Write-Host ""
Write-Host "TEST TOTALS (per-project sums): passed=$totalPassed skipped=$totalSkipped failed=$totalFailed total=$totalAll"
if ($testExit -ne 0 -or $totalFailed -ne 0) {
    Invoke-FailStep "tests" "test run exited $testExit with $totalFailed failed test(s)"
}

# ---------------------------------------------------------------- real-driver lane
Write-Step "Real-driver qualification lane"
$driverExe = $env:COMPUSE_CUA_DRIVER_EXE
if ([string]::IsNullOrWhiteSpace($driverExe)) {
    Write-Host "[SKIPPED] COMPUSE_CUA_DRIVER_EXE is not set; the real-driver qualification lane is SKIPPED, not passed." -ForegroundColor Yellow
}
elseif (-not (Test-Path -LiteralPath $driverExe)) {
    Write-Host "[SKIPPED] COMPUSE_CUA_DRIVER_EXE='$driverExe' does not exist; the real-driver qualification lane is SKIPPED, not passed." -ForegroundColor Yellow
}
else {
    Write-Host "COMPUSE_CUA_DRIVER_EXE='$driverExe' is configured; the driver-gated integration tests ran as part of the suite above (skipped=$totalSkipped across the suite)."
    Write-Host "Interactive/manual GUI qualification remains a separate operator lane; this run only reports what the suite exercised."
}

# ---------------------------------------------------------------- formatting
Write-Step "Formatting verification"
$formatOutput = & $dotnet format .\CompuseAgent.Native.slnx --verify-no-changes --no-restore --verbosity minimal 2>&1
$formatExit = $LASTEXITCODE
$formatOutput | Write-Host
if ($formatExit -ne 0) {
    Invoke-FailStep "format" "dotnet format --verify-no-changes failed with exit code $formatExit"
}

# ---------------------------------------------------------------- git diff --check
Write-Step "git diff --check"
& git diff --check 2>&1 | ForEach-Object { Write-Host $_ }
if ($LASTEXITCODE -ne 0) {
    Invoke-FailStep "diff-check" "git diff --check reported whitespace errors"
}

# ---------------------------------------------------------------- summary
Write-Step "Summary"
if ($passing) {
    Write-Host "ALL REQUIRED STEPS PASSED."
    Write-Host "Tests: $totalPassed passed, $totalSkipped skipped, $totalFailed failed (total $totalAll)."
    exit 0
}
else {
    Write-Host "REQUIRED STEPS FAILED:" -ForegroundColor Red
    foreach ($step in $failedSteps) {
        Write-Host "  - $step" -ForegroundColor Red
    }
    exit 1
}
