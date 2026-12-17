# macOS Keychain-backed persistence

Question: how can a standalone native CLI protect config, recipes and companion world data without making backups of its state directory self-decrypting?

- Apple, Security framework, *SecKeychain.h* and *SecBase.h*, macOS 26 SDK (2026), [Keychain Services](https://developer.apple.com/documentation/security/keychain-services): a generic password is identified by a service and account; adding an existing item reports `errSecDuplicateItem`. The header recommends the newer Data Protection keychain. Its access-group and signing behavior for the standalone GitHub release executable is unverified, so this release uses the user's default file-based keychain.
- Rust Security Framework contributors, *security-framework* 3.7.0, [macOS password bindings](https://docs.rs/crate/security-framework/3.7.0/source/src/os/macos/passwords.rs): `add_generic_password` does not replace an existing item. A competing process can re-read the winning key rather than reseal against a losing key.
- Brian Smith and ring contributors, *ring* 0.17.14, [AEAD implementation](https://docs.rs/crate/ring/0.17.14/source/src/aead/): AES-256-GCM authenticates associated data and requires a unique nonce for a given key. Compuse uses OS-generated 96-bit nonces and distinct purposes for config, world and recipes.

Adopt a small Keychain key and authenticated file envelopes while keeping the existing redaction and atomic-write paths. Reject passing a key to the shell or storing it beside the data. A legacy plaintext file is still readable and is replaced on the next successful save, just as on Windows. Data previously copied outside the store is not erased. Cross-version Keychain authorization prompts for a changed or relocated executable require live verification.
