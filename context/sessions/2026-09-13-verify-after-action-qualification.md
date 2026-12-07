# Session 2026-09-13 — Complete and independently qualify verify-after-action hardening

## Scope

Completed and independently qualified the `verify-after-action` hardening
milestone: fixed the remaining identity, coordinate, transition-verification,
and contract-test gaps, and added a repeatable Windows qualification harness.
No second application recipe, general planner, GUI, or complete routing-policy
implementation was started. All work is uncommitted on
`cursor/track-a-filesystem-prototype`; nothing was committed or pushed.

## Safety defects corrected

- **Index-only element targeting is impossible.** `ElementReference` rejects a
  bare snapshot index; an index must accompany a stable constraint (role, exact
  label, label substring, or automation id). A stale index can never silently
  select a different element. CLI `--target-index`/`--post-index` require a
  stable selector flag. Automation id is now a durable selector (tolerant driver
  parse of `automation_id`, presence pending qualification).
- **Window identity is honest.** The old "fingerprint" compared only
  PID/HWND/app-name and overclaimed strength. A narrow `IWindowIdentityProbe`
  seam (`WindowsWindowIdentityProbe`) reads Windows directly: HWND→PID ownership,
  process creation time (PID-reuse detection), canonical executable path, and the
  top-level UIA runtime id (window-generation identity). It revalidates before
  dispatch and during each observation; replacement before dispatch refuses
  `stale_identity`, replacement after a possible dispatch is `indeterminate`,
  and a previously observable identity that becomes unobservable — or a probe
  fault — fails closed. When Windows exposes no strong marker the limitation is
  recorded, never overclaimed. Title/bounds changes never look like replacement.
  Mutating CLI requests require `--app-name`/`--app-title` so a window is never
  addressed by raw PID+HWND alone.
- **Coordinates are in the driver screenshot space.** Coordinate clicks are
  validated against the captured screenshot width/height (not merely window
  bounds), cross-checked for consistency with window bounds, dispatched with
  `window_id`, and recorded with independently computed X and Y scale factors
  (a scale of one is never assumed). Missing or inconsistent dimensions →
  `coordinates_unavailable`. The serialized coordinate payload is pinned by
  three new adapter contract tests; live confirmation of the pinned 0.27.0 click
  schema is PENDING (no driver configured).
- **Transitions are real transitions.** Desired states (`present`/`absent`) and
  transitions (`element_appears`, `element_disappears`, `window_absent`,
  `window_title_appears`, `window_title_disappears`) are distinct. Transitions
  require a pre-action baseline that contradicts them (already-satisfied →
  `transition_baseline_violated`; truncated/ambiguous baseline fails closed) and
  the transitioned state must be observed on `TransitionConfirmationCount`
  (default 2) consecutive complete observations. Negative tests cover
  already-present, already-absent, same-title replacement, truncated baseline,
  multiple baseline matches, and oscillation.

## Files changed

- `src/Compuse.VerifyAfterAction/VerifyAfterActionModels.cs` (index narrowing,
  AutomationId, Present/Absent vs transition kinds, TransitionConfirmationCount)
- `src/Compuse.VerifyAfterAction/VerifyAfterActionHandler.cs` (probe
  integration, screenshot-space coordinates, transition baseline + stability)
- `src/Compuse.VerifyAfterAction/IWindowIdentityProbe.cs` (new seam + evidence)
- `src/Compuse.VerifyAfterAction/WindowsWindowIdentityProbe.cs` (new Windows
  implementation, P/Invoke + `Interop.UIAutomationClient`)
- `src/Compuse.VerifyAfterAction/VerifyAfterActionCode.cs` (new codes)
- `src/Compuse.CuaDriver/DriverModels.cs` + `WindowsComputerDriver.cs`
  (AutomationId parse)
- `src/Compuse.Cli/VerifyAfterActionCli.cs` (`--app-name`/`--app-title`,
  mutating-identity requirement, index guards, new postcondition spellings)
- `Directory.Packages.props` + `Compuse.VerifyAfterAction.csproj`
  (`Interop.UIAutomationClient` 10.19041.0, MIT) + regenerated lock files
- `THIRD-PARTY-NOTICES.md` (reuse matrix row)
- `tests/Compuse.VerifyAfterAction.Tests/` (FakeIdentityProbe, 67 unit tests,
  pointer/foreground + delayed-settle real-driver tests)
- `tests/Compuse.CuaDriver.Tests/` (3 coordinate-payload contract tests)
- `tests/Compuse.Cli.Tests/` (identity/index/transition CLI wiring tests)
- `eng/verify-windows.ps1` (new harness), `.github/workflows/ci.yml` (new CI
  unit/contract gate)
- `README.md`, `context/CURRENT.md`, `context/NEXT.md`, `context/DECISIONS.md`,
  this session note

## Test totals (per project, full suite without the driver)

- Compuse.Discovery.Tests 10, Compuse.Contracts.Tests 80, Compuse.Routing.Tests
  10, Compuse.Protocol.Tests 63, Compuse.Requests.Tests 13,
  Compuse.ApplicationSurface.Tests 22, Compuse.Runtime.Tests 51,
  Compuse.Filesystem.Tests 8, Compuse.Cli.Tests 32,
  Compuse.VerifyAfterAction.Tests 67 (+3 skipped),
  Compuse.CuaDriver.Tests 71 (+12 skipped), Compuse.DropFiles.Tests 27.
- Aggregate: 454 passed + 16 skipped, 0 failed, total 470. With the driver the
  same 470 pass (16 real-driver integration tests).

## Real-driver qualification

`COMPUSE_CUA_DRIVER_EXE` is NOT configured on this machine, so the real-driver
lane is SKIPPED (never reported as passed). The gated integration tests
(Calculator click round trip with pointer/foreground measurement, delayed settle
commit, disposable Notepad, unobservable target) remain in the suite and run
when the driver is configured; `eng/verify-windows.ps1` reports the lane status.

## Qualification-harness result

`eng/verify-windows.ps1` run locally with no driver: SDK 10.0.302 confirmed,
locked restore OK, Release build 0 warnings/0 errors, full suite 454 passed / 16
skipped / 0 failed, format 0 changes, `git diff --check` clean, real-driver lane
reported SKIPPED, exit 0.

## Remaining limitations (evidence-backed)

- The pinned 0.27.0 `click` tool's accepted fields (legacy `pid`/`window_id` vs
  an exact tagged target) and whether `x`/`y` are window-local screenshot pixels
  are PENDING live qualification; the adapter contract fixtures pin what this
  product sends, not what the driver verifies.
- The client/frame origin offset is not separately modeled; scale factors are
  computed from screenshot vs window-bounds dimensions.
- Window identity is as strong as Windows exposes: elevated or provider-less
  windows may expose no creation-time/executable/UIA markers, in which case the
  limitation is recorded and identity falls back to app-name + driver ownership
  checks.
- A window-title transition still requires one pre-existing target window for
  capture/dispatch; a brand-new process's window cannot be the initial target.

## Commit/PR readiness

Yes — ready for an explicit commit/PR checkpoint: the full local gate passes,
the diff contains only intended source, tests, docs, lock files, the harness,
and the CI workflow, and no real-driver result is overclaimed. Nothing was
committed or pushed.
