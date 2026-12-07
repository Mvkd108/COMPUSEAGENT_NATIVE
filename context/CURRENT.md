# Current state

Last updated: 2026-12-07

## M001–M004 — Contract and runtime foundation

Status: `APPROVED`. Local `main` fast-forwarded to M004
`56b35fcab253df3049aa514dd1e0e2c42bc122a1`.

- SDK `10.0.302`
- Contracts, Protobuf result/request, and `OperationRuntime` public types
  were not modified.

## Track A — Filesystem `drop_files` prototype

Status: implemented and verified. Copy or move physical files into a real
directory and return `committed` only after destination observation (and, for
move, source removal). Overwrite is refused (`collision`); multi-file preflight
is all-or-nothing; destination length mismatch is `indeterminate`
(`integrity_mismatch`); uninspectable destinations are `failed`
(`verification_unavailable`) when no side effect was observed. `IFileOperation`
runs on a dedicated foreground STA; post-dispatch deadline or Ctrl+C returns
`indeterminate` without killing the COM transfer.

## Track B — Application-surface `drop_files` (UI Automation)

Status: implemented and verified. Windows 11 Notepad is an allowlisted recipe.

- Reusable component: FlaUI `FlaUI.Core` + `FlaUI.UIA3` v5.0.0 (MIT) behind
  narrow seams.
- Module: `Compuse.ApplicationSurface` with FlaUI-free seams `IUiaSession`,
  `IWindowDiscovery`, `IApplicationImportBackend`, recipe interfaces, and the
  concrete `FlaUiSession`, `WindowsWindowDiscovery`, `NotepadImportBackend`,
  `NotepadImportRecipe`, `ApplicationRouter`, `ApplicationRecipeCatalog`.
- Explicit recipe selection: only a positively identified Notepad target runs
  the Notepad recipe; other applications refuse with
  `unsupported_application_recipe`. The CLI wires the catalog.
- Source identity is stored in `ApplicationImportPlan` and revalidated
  (`SameObjectAs`) plus length before dispatch; same-length replacement is
  refused with `stale_identity`.
- Verified live: copy import `committed` only after UIA read-back matches;
  move import `committed` with observed source removal; `refused` for
  unsupported recipe, ambiguous window, stale HWND, locked source; `indeterminate`
  for real deadline and verification mismatch; pointer and foreground unchanged.

## Track C — Reusable Windows computer-control foundation (Cua Driver)

Status: implemented, hardened, and verified against the pinned TryCua Cua
Driver (`cua-driver-rs-v0.27.0`, Windows x64, MIT) as a child
`cua-driver mcp` process speaking MCP JSON-RPC over stdin/stdout. The adapter
matches the exact schemas captured from the pinned driver (contract fixtures in
`tests/Compuse.CuaDriver.Tests/WindowsComputerDriverContractTests.cs`).

- Narrow interface: `IWindowsComputerDriver` with typed DTOs. Cua/MCP payloads
  (`CuaMcpClient`, `McpWire`, `IMcpTransport`, `StdioMcpTransport`,
  `McpToolResult`) are internal to the module.
- Transport: `StdioMcpTransport.ReadLineAsync` is a persistent buffered reader
  that retains all unread bytes (multiple frames per OS read, split frames,
  CRLF/LF, EOF unterminated frames, oversized frames, cancellation with a
  buffered partial frame). Verified with a real child process emitting many
  frames in one write.
- Capabilities: initialize/version handshake (refuses < 0.27.0 and >= 1.0.0),
  `health_report`, `list_apps`, `list_windows`, `get_window_state` (UIA tree +
  element tokens + element frames + screenshot + snapshot id), `launch_app`,
  background `click`/`right_click`/`double_click`/`drag`, `set_value`,
  `type_text`, `press_key`, `hotkey`, window-targeted `scroll`, clipboard
  read/write, `bring_to_front`, `get_cursor_position`, `get_desktop_state`
  (a `DesktopState` capture model, not a window list), `verify_state` (the
  documented `expect` predicate array; verdict read from `status`).
- Element identity: element-targeted actions pass `element_token`, or the
  matching `snapshot_id` + `element_index` + `window_id`. Bare indices without
  a snapshot, and pid/window contradictions, are rejected before dispatch.
- Capability enforcement: `DriverPermissionMode.Bounded` sets the documented
  `CUA_DRIVER_PERMISSION_MODE`/`CUA_DRIVER_CAPABILITY_MANIFEST_FILE`/
  `CUA_DRIVER_CAPABILITY_MANIFEST_APPROVED` child environment, validates the
  manifest as an absolute existing file, and fails closed at startup.
  `GrantExistingBrowserProfile` appends `--grant existing-profile`. Ambient
  `CUA_DRIVER_*` permission variables are never inherited; the effective mode
  is visible via `EffectivePermissionMode` / `GetDiagnostics()`.
- Browser surface (disposable driver-owned profiles only): `PrepareBrowserAsync`,
  `BindBrowserAsync`, `SnapshotBrowserAsync`, `NavigateBrowserAsync`,
  `BrowserClickAsync`, `BrowserTypeAsync`, `BrowserScrollAsync`,
  `BrowserSetInputFilesAsync`. Stale page refs refuse with
  `browser_input_trust_unavailable`; browser operations require a session
  label.
- Recording: `StartRecordingAsync` (absolute path + approved-root validation),
  `GetRecordingStateAsync`, `StopRecordingAsync`. Recording is diagnostic
  evidence, never `committed`.
- Process supervision: configured executable path, missing binary →
  `DriverUnavailableException`, start failures wrapped, bounded stderr
  diagnostics, bounded message size (16 MiB default), graceful stdin-EOF
  shutdown then kill, cancellation via `notifications/cancelled` plus
  client-side deadlines, correlation by JSON-RPC id, enforced request-id
  ceiling, no automatic retry of possibly-mutating actions.
- Upstream refusal mapping prefers the driver's structured `code` field:
  `background_unavailable`, `background_occluded`,
  `browser_input_trust_unavailable`, `browser_ref_stale`, `ambiguous_target`,
  stale/expired targets, and permission denials map to `refused`-typed
  results. `DriverActionResult` records the delivery route, delivery mode,
  `Effect`, and `DispatchMayHaveOccurred`. A success without structured action
  content is a protocol error, never a successful dispatch.
- Real-driver qualification (Windows 11): Calculator launch → discovery →
  screenshot → UIA tree → background element-token click (`route=accessibility`,
  `delivery=background`) → independent read-back → `verify_state` satisfied;
  pointer and foreground unchanged around the dispatch. Stale-snapshot
  refusal, background title-bar `drag` refusal (`background_unavailable`),
  cancellation, disposable Notepad set-value round trip, File Explorer
  discovery, bounded-mode deny-by-default, disposable-profile browser flow
  (prepare → bind → navigate → snapshot → stale-ref refusal), and recording
  start/query/stop all pass against the real binary.
- Driver integration tests are gated on `COMPUSE_CUA_DRIVER_EXE`; without it
  the twelve real-driver tests are skipped (inconclusive).

## Verify-after-action (first Compuse-specific feature)

Status: implemented, verified, and hardened. `Compuse.VerifyAfterAction`
executes one Windows action through `Compuse.CuaDriver`, independently observes
the application-owned state afterward, and returns `committed` only when the
requested state is proven by an `ExternalSideEffectObservation`. The handler
owns the capture→act→verify turn, maps driver refusals to `refused`, read-back
mismatch/unavailable to `indeterminate`, and never auto-retries or silently
escalates background refusals to foreground. The `compuse` `verify-after-action`
CLI command uses the product exit-code convention. Qualified against the real
driver in the prior session: Calculator click round trip commits
(`element_label_observed`), disposable Notepad `set_value` round trip commits
(`element_value_observed`) and refuses to run while any Notepad window is open,
unobservable targets refuse (`target_not_found`). The correction and
qualification slice below is complete; the real-driver lane was re-reported as
SKIPPED (not re-passed) because `COMPUSE_CUA_DRIVER_EXE` is not configured on
this machine.

### Hardened and corrected slice (deterministic and safe)

- **Deterministic element resolution.** Selector resolution is three-way:
  zero matches → `target_not_found` (or `postcondition_target_missing`),
  exactly one match → proceed, multiple matches → `ambiguous_target` with no
  dispatch. `ElementReference` narrows by exact label (`LabelEquals`), automation
  id, or an explicit element `Index` that must accompany a stable constraint —
  index-only references are rejected at construction, so a stale index can never
  silently select a different element. Truncated snapshots are detected from
  `TotalElementCount`, element count vs the capture cap, depth, and
  `capture_coverage`; a truncated search never yields a definitive not-found —
  the finding is `snapshot_incomplete`.
- **Window identity (honest, probe-based).** PID+HWND+app-name is explicitly not
  described as "strong" identity. `IWindowIdentityProbe`/
  `WindowsWindowIdentityProbe` reads Windows directly — HWND→PID ownership
  (`GetWindowThreadProcessId`), process creation time (`GetProcessTimes`,
  detects PID reuse), canonical executable path (`QueryFullProcessImageName`),
  and the top-level UIA runtime id (`CUIAutomation.ElementFromHandle(...)
  .GetRuntimeId()`, a window-generation identity). The probe runs at capture,
  immediately before dispatch, and during each post-action observation; a
  changed identity refuses `stale_identity` before dispatch and is `indeterminate`
  after a possible dispatch. A previously observable identity that becomes
  unobservable fails closed; a probe fault fails closed. When Windows exposes no
  strong marker the limitation is recorded, never overclaimed. Title and bounds
  changes never look like replacement. `WindowIdentityHint` (app name / title)
  pins the first capture; mutating CLI requests require `--app-name` or
  `--app-title` so a window is never addressed by raw PID+HWND alone; the
  `list_windows(pid)` cross-check is retained before dispatch.
- **Coordinates (driver screenshot space).** Coordinate clicks are window-local
  pixels in the `get_window_state` screenshot space, validated against the
  captured screenshot width/height, cross-checked for consistency with the
  captured window bounds, dispatched with `window_id` (never escaping the
  window), and recorded with independently calculated X and Y scale factors — a
  scale factor of one is never assumed. Missing or inconsistent screenshot
  dimensions refuse with `coordinates_unavailable`; out-of-range coordinates
  refuse with `coordinates_out_of_bounds`. The exact serialized coordinate
  payload is pinned by adapter contract fixtures and is PENDING live
  qualification against the pinned 0.27.0 binary.
- **Honest delivery modes.** `foreground` is accepted only for element and
  coordinate clicks (and `observe-only`); every other action kind is
  background-only and a foreground request is rejected at construction
  (`invalid request`). Requested and actual delivery mode plus route are
  recorded in evidence; background refusal never falls back to foreground.
- **Transition semantics.** Desired states (`present`/`absent`) and transitions
  (`element_appears`, `element_disappears`, `window_absent`,
  `window_title_appears`, `window_title_disappears`) are distinct. A transition
  requires a pre-action baseline that contradicts it: an already-satisfied
  condition refuses `transition_baseline_violated` before dispatch; a truncated
  or ambiguous baseline fails closed (`snapshot_incomplete`/`ambiguous_target`).
  The transitioned state must be observed on `TransitionConfirmationCount`
  (default 2) consecutive complete observations, so a state that oscillates
  during the settle window is never reported as changed. `window_title_*`
  transitions require a baseline `list_windows(pid)` match state, so a same-title
  window replaced by a different window is not reported as appearing or
  disappearing.
- **Eventual verification.** The single post-action snapshot is replaced by a
  bounded verification-settle loop: a short configurable polling interval
  (`VerifyAfterActionOptions.PollInterval`, default 150 ms) inside a
  configurable settle window (`SettleTimeout`, default 2 s), with the operation
  deadline as the hard limit. Re-observation may repeat; the mutating action is
  dispatched at most once and never retried. Proven postcondition →
  `committed`; contradiction after the settle window → `indeterminate`
  (`verification_failed`); incomplete/truncated/unavailable observation after a
  possible dispatch → `indeterminate` (`verification_unavailable`); pre-dispatch
  inability to identify a unique safe target → `refused`.
- **Correct evidence timing.** `context.Clock.UtcNow` is captured separately for
  every observation and terminal finding (never reusing the operation-start
  timestamp); verification-attempt count, final observation reason, snapshot id,
  available identity markers, and coordinate scale factors are recorded without
  storing sensitive UI content. A driver success remains `OsApiReturn`
  diagnostic evidence and can never establish commitment.
- **Bounded driver permissions in the CLI.** `verify-after-action` defaults to
  the bounded capability-manifest mode and fails closed without `--manifest`;
  the broader standard permission set requires the explicit `--standard` option
  and is never implied. The manifest path is validated by the existing driver
  startup validation; ambient `CUA_DRIVER_*` permission variables never change
  the effective policy; `permission_mode=<effective>` is printed to stderr.
- **Qualification harness.** `eng/verify-windows.ps1` reproduces the complete
  local verification sequence (SDK pin check, locked restore, zero-warning
  Release build, full suite with per-project totals, format check,
  `git diff --check`) and reports the real-driver lane as SKIPPED when
  `COMPUSE_CUA_DRIVER_EXE` is unavailable — never as passed. A hosted CI workflow
  (`.github/workflows/ci.yml`) runs the deterministic unit/contract gate; real
  GUI qualification remains an interactive/manual lane.

## Intentionally absent

No OLE application drop, private C ABI, GUI, Hyper-V, networking, installers,
pointer/mouse fallback, or overwrite/recycle. No Cua Driver optional vision
components, cloud Fleets, Lume VMs, or training infrastructure. Foreground
input is not a silent fallback.

## Known operational notes

- SDK `10.0.302` is installed user-locally under
  `%LOCALAPPDATA%\Microsoft\dotnet`.
- Windows 11 Notepad routes `notepad.exe` launches into the existing packaged
  `Notepad` process; window discovery matches by process name and HWND
  enumeration, never by assuming the launcher PID owns a window.
- Cua Driver element tokens are session-scoped and short-lived: keep one driver
  session per capture→act→verify turn and refresh `get_window_state` before
  acting after any gap.
- The Cua Driver binary is never downloaded or updated by the product; an
  operator installs it once (`irm https://cua.ai/driver/install.ps1 | iex` or
  the pinned release zip) and points the adapter at the executable path.
- The full automated suite runs the driver integration tests only when
  `COMPUSE_CUA_DRIVER_EXE` is set; otherwise they are skipped.

Verified on SDK `10.0.302`: Release 0 warnings, format 0 changes, 470 tests
passed with the real-driver integration tests enabled (454 passed + 16 skipped
when the driver is not configured), 0 failed. Real Calculator, disposable
Notepad, File Explorer, and disposable-profile Edge qualification all observed
external side effects and unchanged pointer/foreground for background actions.
`verify-after-action` qualified live against Calculator and disposable Notepad
in the prior session; this session's real-driver re-qualification lane is
SKIPPED because `COMPUSE_CUA_DRIVER_EXE` is not configured here.

Operational note: packaged Notepad launches with a file argument reuse an
already-open Notepad window and replace its document. The qualification test
refuses to run while any Notepad window is open; the user's
`maisha cheklist.txt` file is intact on disk, but its open Notepad window was
closed during qualification and has not been restored.

Verify-after-action operational notes:

- Element selectors must resolve to exactly one element in a complete snapshot;
  ambiguous selectors refuse with `ambiguous_target` and never dispatch. Exact
  labels (`--target-label`/`--post-label`) and automation ids are preferred over
  substring matching. An element index (`--target-index`/`--post-index`) is
  narrowing-only and must accompany a stable constraint; index-only references
  are invalid.
- Coordinate clicks are window-local pixels in the `get_window_state` screenshot
  space, validated against the captured screenshot width/height. The captured
  window bounds are the window frame, so the client/frame origin offset is not
  separately modeled; scale factors are computed independently per axis and
  recorded. Whether the pinned 0.27.0 `click` tool accepts the serialized
  `pid`/`window_id`/`x`/`y` payload is PENDING live qualification.
- Window identity is as strong as Windows exposes: process creation time,
  executable path, and the UIA runtime id are captured when available; elevated
  or provider-less windows may expose none, in which case the limitation is
  recorded and identity falls back to app-name + driver ownership checks (never
  described as strong). Same-application same-HWND replacement is detected when
  Windows exposes a changed UIA runtime id.
- A window-title transition postcondition targets a *new* window in the same
  process by title substring and requires a baseline `list_windows(pid)` match
  state; a request still requires one pre-existing target window for capture and
  dispatch, so a brand-new process's window cannot be the initial target.
- `eng/verify-windows.ps1` is the repeatable qualification harness; run it with
  `COMPUSE_CUA_DRIVER_EXE` set for the real-driver lane, otherwise the lane is
  reported skipped.
- The default CLI permission mode is bounded and fails closed without
  `--manifest`; `--standard` explicitly selects the broader permission set.
