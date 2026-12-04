# Receipts and earned trust (idea 7)

Date: 2026-12-04. Decision record: `docs/adr/0034-receipts-and-track-record.md`.

## Questions

1. How can a log of the agent's actions show tampering, without storing what the user typed or read?
2. Can a verified track record let the agent skip confirmations, given `AGENTS.md` §6?

## Sources

| Key | Source | Opened |
|---|---|---|
| [RFC9162] | B. Laurie, E. Messeri, R. Stradling. *Certificate Transparency Version 2.0.* RFC 9162, Experimental, December 2021. https://www.rfc-editor.org/rfc/rfc9162 | Yes: Sections 1 and 2.1 through the start of 2.1.2 |
| [AGENTS] | `AGENTS.md` §6, this repository | Yes |
| [sha2] | RustCrypto `sha2` crate 0.11.3, crates.io, license "MIT OR Apache-2.0" (read from its `Cargo.toml`) | License only |

Not cited: Schneier and Kelsey's paper on secure audit logs. Its page at schneier.com returned 404, so it was not read. Whether its forward-secure MAC scheme would suit us remains **unverified**.

## What each source says

- **[RFC9162] §2.1.1** hashes leaves as `HASH(0x00 || d)` and nodes as `HASH(0x01 || left || right)`. It explains: "this domain separation is required to give second preimage resistance."
  - We adopt the principle, not the Merkle tree. Each digest we compute starts with its own domain string (`compuse-receipt-v1`, `compuse-target-v1`, `compuse-snapshot-v1`), so one kind of digest can never pass for another.
  - We also length-prefix every field, so two different field lists cannot encode to the same bytes.
- **[RFC9162] §1** warns that a log can show "different, inconsistent views of itself to different clients". A log the attacker controls end to end proves nothing.
  - So our chain is **tamper-evident, not tamper-proof**. Someone who can rewrite the whole file can recompute every digest.
  - Anchoring the head outside the machine is an open question. Options: print it to the user, or send it to a second device.
- **[AGENTS] §6** requires confirmation for destructive, **external**, financial, credential-related and irreversible actions. It also bans writing typed values, page text, screenshots or credentials to diagnostics.

## What we adopt

- **One receipt per attempted action:** declined, failed, stale, unverified or verified.
  - Each receipt holds the action kind, the risk, whether the user confirmed it, and the outcome.
  - It holds a SHA-256 digest of the snapshot before and after the action, and a digest of the target (application, action, role, name).
  - Receipts link by `previous` digest from a genesis digest of all zeros.
- **No text in receipts.** Labels and typed values appear only inside digests. A password element's name and value never enter a snapshot digest (tested).
- **A track record per (application, action, target)**, computed from the receipts. It is shown with each confirmation request. It never answers the request.

## What we reject, and why

- **Skipping confirmation once trust is earned.** ADR 0032 planned this for actions that are not destructive, financial, credential or irreversible. That leaves only `Risk::External`, and §6 requires confirmation for external actions too.
  - So earned autonomy would break an invariant that `AGENTS.md` marks as fixed. It is not built. The owner must decide whether a standing approval the user grants explicitly counts as confirmation.
- **A Merkle tree** as in RFC 9162. It gives inclusion proofs for third-party auditors, which we do not have. A linear chain verifies a whole local file in one pass.
- **Plain-text receipts.** They are easier to read, but they would put page text on disk.

## Open

- Anchor the chain head outside the machine.
- Short labels can be guessed by hashing candidate names, so target digests do not hide common button names.
  - That is acceptable for labels such as "Send". It may not be for page text, which is why snapshots are hashed whole.
  - A keyed digest would need key storage.
