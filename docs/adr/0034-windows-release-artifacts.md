# 0034 — Package and verify Windows release artifacts

Use one PowerShell packaging script in CI and locally. Preserve the existing portable ZIP and add a per-user x64 WiX MSI. Publish both with a SHA256SUMS file; the installer verifies the exact ZIP entry before extraction or installation. Older releases can still supply SHA256SUMS.txt if the new filename returns 404. See [Windows release packaging research](../research/windows-release-packaging.md).

WiX CLI is sufficient for the single executable, without a new Cargo build tool or a system-wide installer dependency. An MSI-only release would remove the portable and script installation paths. A signed artifact or separately authenticated manifest would add provenance, but signing infrastructure is outside this change. No build-time or download-time performance claim is made.
