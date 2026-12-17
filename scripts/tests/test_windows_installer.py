import base64
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


POWERSHELL = shutil.which("powershell") or shutil.which("pwsh")
INSTALLER = Path(__file__).resolve().parents[1] / "install.ps1"
ASSET = "compuse-windows-x86_64.zip"


@unittest.skipUnless(POWERSHELL, "PowerShell is unavailable")
class WindowsInstallerTests(unittest.TestCase):
    def test_script_install_takes_precedence_over_msi(self):
        script = r"""
$source = Get-Content -Raw -LiteralPath $env:COMPUSE_INSTALL_SCRIPT
$ast = [System.Management.Automation.Language.Parser]::ParseInput($source, [ref]$null, [ref]$null)
$function = $ast.Find({ param($node) $node -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $node.Name -eq 'Set-CompusePathFirst' }, $false)
. ([scriptblock]::Create($function.Extent.Text))
Set-CompusePathFirst 'C:\Users\Alice\AppData\Local\CompuseAgent\;C:\Other;C:\Users\Alice\AppData\Local\compuse\bin' 'C:\Users\Alice\AppData\Local\compuse\bin' 'C:\Users\Alice\AppData\Local\CompuseAgent'
"""
        result = subprocess.run(
            [POWERSHELL, "-NoProfile", "-NonInteractive", "-EncodedCommand",
             base64.b64encode(script.encode("utf-16-le")).decode("ascii")],
            env={**os.environ, "COMPUSE_INSTALL_SCRIPT": str(INSTALLER)},
            capture_output=True,
            text=True,
            timeout=20,
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(result.stdout.strip(), r"C:\Users\Alice\AppData\Local\compuse\bin;C:\Other")

    def verify(self, manifest: str) -> subprocess.CompletedProcess[str]:
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory)
            (path / ASSET).write_bytes(b"downloaded archive fixture")
            (path / "SHA256SUMS").write_text(manifest, encoding="ascii")
            script = """
$ErrorActionPreference = 'Stop'
$env:TEMP = $env:COMPUSE_INSTALL_FIXTURE
$env:LOCALAPPDATA = $env:COMPUSE_INSTALL_FIXTURE
function Invoke-WebRequest {
    param([switch]$UseBasicParsing, [string]$Uri, [string]$OutFile)
    $name = ($Uri -split '/')[-1]
    Copy-Item -LiteralPath (Join-Path $env:COMPUSE_INSTALL_FIXTURE $name) -Destination $OutFile
}
try {
    & $env:COMPUSE_INSTALL_SCRIPT -VerifyOnly
} catch {
    Write-Output $_.Exception.Message
    exit 1
}
"""
            result = subprocess.run(
                [POWERSHELL, "-NoProfile", "-NonInteractive", "-EncodedCommand",
                 base64.b64encode(script.encode("utf-16-le")).decode("ascii")],
                env={**os.environ, "COMPUSE_INSTALL_FIXTURE": str(path),
                     "COMPUSE_INSTALL_SCRIPT": str(INSTALLER)},
                capture_output=True,
                text=True,
                timeout=20,
            )
            self.assertEqual(sorted(item.name for item in path.iterdir()), ["SHA256SUMS", ASSET])
            return result

    def test_accepts_exact_matching_asset(self):
        digest = hashlib.sha256(b"downloaded archive fixture").hexdigest()
        result = self.verify(f"{'0' * 64}  {ASSET}.unrelated\n{digest}  {ASSET}\n")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn(f"SHA256 verified: {ASSET}", result.stdout)

    def test_rejects_a_tampered_asset(self):
        result = self.verify(f"{'0' * 64}  {ASSET}\n")
        self.assertEqual(result.returncode, 1)
        self.assertIn(f"SHA256 mismatch for {ASSET}", result.stdout)

    def test_rejects_an_ambiguous_manifest(self):
        result = self.verify(f"{'0' * 64}  {ASSET}\n" * 2)
        self.assertEqual(result.returncode, 1)
        self.assertIn(f"Expected exactly one SHA256SUMS entry for {ASSET}", result.stdout)
