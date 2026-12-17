# 0032. Keychain-backed storage envelopes for the standalone macOS CLI

- Status: Accepted
- Governs: `compuse-macos/src/keychain.rs`, `compuse-cli/src/{storage,config}.rs`
- Research: [macOS Keychain-backed persistence](../research/macos-keychain.md)

The usual credentials-only approach stores each credential as a generic password, leaving other files unprotected. The alternative of storing whole serialized records in Keychain would move large world and recipe payloads through Keychain IPC and complicate independently named files. A process-cached key could avoid most Keychain calls, but would extend access after Keychain locking and keep key material in memory longer. Neither is measured or adopted.

Use one random 256-bit key in the default Keychain and versioned AES-256-GCM file envelopes. Only a write may create a missing key; creation is add-only so races cannot overwrite the winner. The file format is the version marker, 12-byte nonce, ciphertext and tag. Authenticate the existing per-store purpose, so one store cannot load another's ciphertext. Do not write plaintext if Keychain access fails. Reuse the stores' redaction, serialization and staging semantics. Do not overwrite unreadable config on a config edit.
