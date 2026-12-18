# Windows release packaging

How can CI and a local Windows machine produce the same ZIP/MSI layout, and how can the installer reject an archive whose digest does not match its release manifest?

- FireGiant, [WiX v3 overview](https://docs.firegiant.com/wix3/overview/) and [Component schema](https://docs.firegiant.com/wix3/xsd/wix/component/): build the MSI database with Candle and Light from a WiX source file. WiX 3.14.1 can run from an unpacked tool archive without a global installation.
- Microsoft, [Windows Installer ProductVersion](https://learn.microsoft.com/en-us/windows/win32/msi/productversion): MSI uses three numeric fields; the maximums are 255, 255, and 65,535. Use the tag version, not the workspace package version.
- Microsoft, [Windows Installer ICE38](https://learn.microsoft.com/en-us/windows/win32/msi/ice38): a per-user profile component requires an HKCU registry key path.
- Microsoft, [Get-FileHash](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.utility/get-filehash): SHA-256 covers exact artifact bytes and can be computed before extraction.

Build locally in a Windows MSVC developer shell:

```powershell
cargo build --release -p compuse-cli --locked
.\scripts\package-windows.ps1 -Version v1.3.0 -WixBin C:\path\to\wix314
```

The outputs are under `target/windows-release` by default. With the artifacts published, `install.ps1 -Version <tag> -VerifyOnly` verifies the ZIP without installing or running it. The MSI is per-user, installs under `%LOCALAPPDATA%\CompuseAgent`, and adds that directory to the user PATH. It uses a separate directory from the script install so the MSI uninstaller does not remove a script-managed binary.

WiX runs MSI validation with warnings promoted to errors. ICE91 is excluded because it warns about the profile destination in the hypothetical case of a per-machine install, which this package does not support.

The manifest detects a corrupt or mismatched download but is not a signature. It cannot establish provenance if both the artifact and manifest on the release are compromised.
