# 0034. Hash-chained receipts and a track record shown at confirmation

- Status: Accepted. Earned autonomy itself is **not** built; it needs an owner decision (below).
- Date: 2026-12-04.
- Governs: `crates/compuse-agent/src/receipt.rs`; `Engine::with_receipts`; `ConfirmationRequest::track_record`; `compuse run --receipts`, `compuse run --goal`, `compuse receipts`; the receipt metrics in `crates/compuse-bench`.
- Research: `docs/research/receipts-and-trust.md`.

## Context

Idea 7 of ADR 0032 has two parts:

- a receipt for every action;
- autonomy that grows with a verified track record.

ADR 0032 kept destructive, financial, credential and irreversible actions out of earned autonomy. But `AGENTS.md` §6 also lists **external** actions as always needing confirmation. `Risk::External` is the only other risk level that asks. So there is no class of confirmation that earned trust may skip without changing a fixed invariant.

## Decision

- `ReceiptLog` appends one `Receipt` per attempted UI action or tool call. A receipt holds:
  - sequence, previous digest, application, action kind, risk, confirmed, outcome;
  - SHA-256 digests of the snapshots before and after;
  - a SHA-256 digest of the target.
  - The receipt's own digest covers all of that and starts with a domain string, following RFC 9162 §2.1.1's domain separation.
- `verify` checks sequence, links and digests. `load` refuses a broken chain. Files are written with mode 0600 and replaced atomically, like `RecipeBook`.
- No text enters a receipt, and password elements contribute only their handle and role to a snapshot digest. Both are tested.
- Before each confirmation the engine looks up the `TrackRecord` (approved, verified, declined, failed) for the same application, action and target, and passes it in `ConfirmationRequest`.
  - The terminal confirmer prints it.
  - **The user is still asked every time** (tested: three approvals, then a fourth request still asks).
- Receipts are opt-in (`with_receipts`, `--receipts FILE`). Without them the engine is unchanged.
- `compuse run --goal JSON` exposes ADR 0033's goals on the command line.

## Owner decision needed

Should a standing approval count as the confirmation §6 requires? For example: "always allow *send* in Mail to this recipient", granted explicitly after N verified receipts. If yes, §6 should say so, and this ADR gets a follow-up. Until then, nothing skips a confirmation.

## Measurement

`cargo run --release -p compuse-bench`, same machine, synthetic window, one action per run. p50 in µs:

| Metric | Before | After |
|---|---|---|
| `engine_run_two_steps_with_zero_latency_backend_and_planner` (receipts off) | 189.12 | 182.04 to 205.27 across three runs (within machine noise; code path unchanged) |
| `engine_run_two_steps_with_receipts` | — | 222.1 / 223.82 / 243.91 (about +40 µs over receipts off in the same run) |
| `receipt_snapshot_digest` | — | 16.2 to 17.0 |

- About 40 µs per action is small next to observation, which is measured in milliseconds on real apps (`docs/performance.md`).
- Bytes and tokens sent to the model are unchanged (14 994 bytes per step).

## Alternatives considered

- **Conventional: an unstructured action log.** It cannot show tampering, and it tends to capture text. Rejected.
- **Earned autonomy that skips confirmation for `External` actions.** Rejected for now: it conflicts with §6.
- **Merkle tree with inclusion proofs (RFC 9162).** No third-party auditor exists to use the proofs. Rejected for now.
- **Caching the "after" digest to reuse as the next action's "before".** Tried and measured: no change on the benchmark, whose runs have one action each. Reverted under §8. Re-propose it with a multi-action benchmark.
- **Keyed (HMAC) target digests.** Would hide guessable labels, but needs key storage. Open.
