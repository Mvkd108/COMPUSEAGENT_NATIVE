# Session 2026-09-11 — First Compuse feature: verify_after_action

## Scope

Implemented the prepared `context/prompts/VERIFY-AFTER-ACTION.md` feature on
the verified foundation: execute one Windows action through
`Compuse.CuaDriver`, then independently observe the application-owned state
afterward and return `committed` only when the requested state is proven.
Checked in the foundation checkpoint commit
("Add verified Windows computer-control foundation", `5ee2c34`) and pushed the
branch; PR #1 titled "Add Windows application automation and Cua Driver
foundation" is open against `main`.

## New module — Compuse.VerifyAfterAction

- `VerifyAfterActionRequest` names exactly one action (element click,
  coordinate click, `set_value`, `type_text`, `press_key`, `hotkey`, scroll,
  observe-only), one window, an explicit delivery mode (`background` default,
  `foreground` explicit), and one application-owned postcondition
  (`value_equals`, `label_contains`, `exists`, `enabled`, `selected`).
- `ElementReference` addresses an element by stable selector (role / label
  substring); the handler resolves it to a fresh element token from its own
  snapshot, so callers never hold a pre-captured token that a new snapshot
  would invalidate.
- Outcome mapping: driver refusal → `refused` with the mapped code; driver
  failure/protocol/disconnect → `failed`; read-back proves the postcondition →
  `committed` with an `ExternalSideEffectObservation`; read-back contradicts →
  `indeterminate` (`verification_failed`); read-back unavailable after dispatch
  → `indeterminate` (`verification_unavailable`); unobservable target →
  `refused` (`target_not_found`/`target_exited`); cancellation before dispatch
  → `refused` (`cancelled`). The driver success return is recorded as
  `OsApiReturn` diagnostic evidence only.
- Background refusals never escalate to foreground; possibly-mutating actions
  are never auto-retried; `observe-only` performs no input.
- CLI `compuse verify-after-action` with `--driver`/`COMPUSE_CUA_DRIVER_EXE`;
  exit codes 0 committed, 1 invalid, 2 refused, 3 failed, 4 indeterminate.

## Verification

- 23 unit tests (outcome-mapping table, no silent commitment, invalid-request
  validation) and three real-driver integration tests (Calculator click round
  trip commits via `element_label_observed`; disposable Notepad `set_value`
  round trip commits via `element_value_observed` and refuses to run while any
  Notepad window is open; unobservable target refuses with `target_not_found`).
- Full suite with driver: 408 passed / 0 failed / 0 skipped; unconfigured:
  393 passed / 15 skipped / 0 failed. Locked restore clean, Release 0/0,
  format 0 changes.
- CLI live: `compuse verify-after-action` against a real Calculator committed
  with `external_side_effect_observation:element_label_observed` (exit 0) and
  refused an unobservable window with `target_not_found` (exit 2).

## First action next session

Wire the routing policy end-to-end or add the second application recipe; commit
and merge the foundation + verify-after-action PRs only when explicitly
requested.
