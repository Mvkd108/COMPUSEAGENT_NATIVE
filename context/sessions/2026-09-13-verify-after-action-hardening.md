# Session 2026-09-13 — Harden verify-after-action into a safe, deterministic primitive

## Scope

Hardened `Compuse.VerifyAfterAction` into a safe, deterministic Windows action
primitive before adding more application recipes or a multi-step planner. No
LLM planner, GUI, installer, networking, OLE drop, browser-profile access,
mouse/focus fallback, or driver vendoring was added. All work is uncommitted on
`cursor/track-a-filesystem-prototype`; nothing was committed or pushed.

## What changed

- `VerifyAfterActionModels.cs`: `ElementReference` gains `LabelEquals` and
  `Index` narrowing; new `ElementResolution` result types (Found/NotFound/
  Ambiguous/Incomplete); postconditions gain `Absent`, `WindowAbsent`,
  `WindowTitleAppears`, `WindowTitleDisappears`; new `WindowIdentityHint` and
  `VerifyAfterActionOptions`; `VerifyAfterActionRequest` rejects foreground for
  background-only action kinds at construction.
- `VerifyAfterActionHandler.cs`: three-way deterministic resolution; truncation
  detection (`snapshot_incomplete`); captured window fingerprint revalidated on
  every observation plus pre-dispatch `list_windows(pid)` cross-check and
  optional identity hint (`stale_identity`); coordinate clicks validated inside
  captured window bounds and dispatched with `window_id`; bounded settle loop
  (configurable poll interval + settle window, operation deadline as hard
  limit, dispatch at most once); per-observation `context.Clock.UtcNow`
  evidence timestamps; `verification_attempts` and final-observation reason
  evidence; `window_absent`/`window_title_*` window postconditions.
- `Compuse.CuaDriver`: `ClickRequest` gains an optional `windowId` for
  window-bound coordinate clicks; `BuildClickArguments` emits `window_id` for
  coordinate clicks so they cannot escape the intended window.
- `VerifyAfterActionCli.cs`: default bounded capability-manifest permission
  mode (`--manifest`), explicit `--standard` for broader permissions
  (never implied), `permission_mode=<effective>` diagnostics, `--target-label`/
  `--post-label`/`--target-index`/`--post-index` flags, `window-absent`/
  `window-title-appears`/`window-title-disappears` postcondition kinds.
- Tests: 50 unit tests in `Compuse.VerifyAfterAction.Tests` (was 23) covering
  ambiguous/zero/one-match resolution, truncated snapshots, stale/substituted
  windows, window-bound coordinates, delivery-mode rejection, delayed settle
  commit with exactly one dispatch, timeout after dispatch → indeterminate,
  appearance/disappearance postconditions, and strictly-increasing evidence
  timestamps under a ticking clock. CLI tests grew to 24 (was 17) covering the
  bounded/standard wiring, manifest rejection, and diagnostics.

## Verification

- Locked restore clean; Release build 0 warnings / 0 errors; format 0 changes
  (229 files); `git diff --check` clean.
- Full suite without the driver: 426 passed + 15 skipped (real-driver
  integration tests gated on `COMPUSE_CUA_DRIVER_EXE`), 0 failed, total 441.
  With the driver the same 440 pass.

## Documented limitations (honest)

- Coordinate clicks are window-local physical pixels validated against the
  captured window frame bounds; the client/frame origin offset is not
  separately modeled (no DPI/client-origin seam in the driver surface).
- A `window_title_appears` postcondition targets a new window in the *same*
  process by title substring; a request still requires one pre-existing target
  window, so a brand-new process's window cannot be the initial target.
- The settle loop uses polling; the driver `verify_state` predicate tool is
  intentionally not used as the commitment observation (it is the driver's own
  evaluation, diagnostic only).
- Truncated snapshots are conservative: any element-based dispatch or
  postcondition that cannot establish uniqueness refuses with
  `snapshot_incomplete`.
- Real-driver re-qualification of the settle loop, identity revalidation, and
  bounded-manifest runs is pending a configured `COMPUSE_CUA_DRIVER_EXE`.

## Next session

Commit/merge only when explicitly requested. Continue with the second
application recipe or end-to-end routing-policy wiring, and re-qualify
`verify-after-action` live once the driver is configured.
