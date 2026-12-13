# Next steps

North star: `docs/product/owner-vision-prompt.md` (both halves: best-in-market computer-use agent + active companion layer on top).

## Completed foundation

- M001–M004 immutable contracts, Protobuf `compuse.v1`, and `OperationRuntime`.
- Track A (Shell `IFileOperation` `drop_files`), Track B (FlaUI Notepad recipe), Track C (supervised `cua-driver` `0.27.0` MCP adapter).
- `Compuse.VerifyAfterAction` hardened with deterministic selectors, probe-based Windows identity (`WindowsWindowIdentityProbe` with fixed `QueryFullProcessImageNameW`), screenshot-space coordinates, baseline-to-final transition verification, bounded permissions default, `eng/verify-windows.ps1`, and `.github/workflows/ci.yml`.
- `Compuse.AgentLoop` (Layer 1 Hands + Layer 5 Personal Models): multi-step verified task runner (`ExecuteAsync` + dynamic `ExecutePlannedAsync` over `IAgentPlanner`), `OpenAiCompatibleAgentPlanner` HTTP adapter (fail-closed JSON + server allowlist), `IExternalActionGate` confirmation gate, concrete supervised stdio MCP client (`StdioMcpToolClient` + `McpServerRegistry`), routine/muscle-memory replay (`RoutineRecorder`, `RoutineCompiler`, `RoutineStore`) preserving external-action gates, `RoutineDiscoveryEngine` (Scenario 7), end-to-end `ActionRoutePolicy`, verified trace recording, and eval-gated JSONL dataset export (`TraceDatasetExporter`, `DatasetEvalGate`).
- `Compuse.Observer` (Layer 2 Eyes + Layer 3 Memory + Layer 4 Judgment): opt-in/pausable `ObserverPolicy`, event-driven Windows UIA subscriptions (`WindowsUiaEventObserver`), pre-storage `TextRedactor`, Windows DPAPI-encrypted `DpapiTimelineStore`, `DpapiAgentHookStore`, and `DpapiCommitmentStore`, `SessionSwitchboard` merging live UIA windows + agent hooks (Scenario 1), `ContextResumer` (Scenario 2), `Recall` (Scenario 3), `CommitmentDetector` + `CommitmentTracker` with observed loop closure (Scenario 4), `CollisionDriftDetector` (Scenario 5), `DailyDigestBuilder` stand-up drafts (Scenario 6), and `StuckSessionDetector` (Scenario 8).
- Launchable Windows Tray Companion (`WindowsTrayCompanion` in `Compuse.Cli`, `compuse launch --enable`, and `eng/launch-companion.ps1`): persistent system-tray icon, `Ctrl+Alt+P` pause/resume hotkey, `Ctrl+Alt+S` switchboard check hotkey, tray context menu, DPAPI storage under `%LOCALAPPDATA%\Compuse\`, and full CLI suite (`switchboard`, `hook`, `resume`, `recall`, `commitments`, `digest`, `warnings`, `discover-routines`, `launch`).

## Launch & Remaining Operator Steps

1. **Launch now:** run `.\eng\launch-companion.ps1` (or `compuse launch --enable`) to start the Windows system-tray companion (`Ctrl+Alt+P` to pause/resume, `Ctrl+Alt+S` for switchboard status).
2. **Live-qualify `cua-driver` `0.27.0` (optional operator lane):** install the pinned `cua-driver.exe`, set `COMPUSE_CUA_DRIVER_EXE`, and run `.\eng\verify-windows.ps1` to clear the 16 skipped real-driver tests.
3. **Optional future extensions:** voice interface (Scenario 9) and external fine-tuning job runner consuming `TraceDatasetExporter` + `DatasetEvalGate` JSONL output.

Do not vendor CUA/UFO source. Do not add a silent mouse or focus fallback. Never store unredacted secrets or plaintext screen memory on disk.
