# Next steps

North star: `docs/product/owner-vision-prompt.md` (both halves: best-in-market computer-use agent + active companion layer on top).

## Completed foundation

- M001–M004 immutable contracts, Protobuf `compuse.v1`, and `OperationRuntime`.
- Track A (Shell `IFileOperation` `drop_files`), Track B (FlaUI Notepad recipe), Track C (supervised `cua-driver` `0.27.0` MCP adapter).
- `Compuse.VerifyAfterAction` hardened with deterministic selectors, probe-based Windows identity (`WindowsWindowIdentityProbe` with fixed `QueryFullProcessImageNameW`), screenshot-space coordinates, baseline-to-final transition verification, bounded permissions default, `eng/verify-windows.ps1`, and `.github/workflows/ci.yml`.
- `Compuse.AgentLoop` (Layer 1 Hands): multi-step verified task runner, `IExternalActionGate` confirmation gate, `IMcpToolClient` external tool seam, and verified trace recording.
- `Compuse.Observer` (Layer 2 Eyes + Layer 3 Memory + Scenario 1 Switchboard): opt-in/pausable `ObserverPolicy`, pre-storage `TextRedactor` (password/secret scrubbing), Windows DPAPI-encrypted `DpapiTimelineStore` with local recall, and `SessionSwitchboard` wired into `compuse switchboard`.

## Immediate roadmap

1. **Live-qualify `cua-driver` `0.27.0`:** point `COMPUSE_CUA_DRIVER_EXE` at the pinned `cua-driver.exe`, run `.\eng\verify-windows.ps1`, clear the 16 skipped real-driver tests, and confirm coordinate-click `window_id` and `automation_id` payloads.
2. **Level up Layer 1 (Hands):**
   - Connect a concrete MCP stdio/HTTP client behind `IMcpToolClient` for real external MCP servers (files, GitHub, messaging).
   - Wire a planner adapter into `Compuse.AgentLoop` + routine/muscle-memory replay over verified traces.
   - Wire the routing policy end-to-end (documented API -> semantic backend -> UIA -> Cua Driver background -> visual -> explicitly authorized foreground).
3. **Level up Layer 2–4 (Active Helper):**
   - Add event-driven Windows UIA subscriptions (`AddAutomationEventHandler` / focus & text-changed events) into `Compuse.Observer` with near-zero idle CPU.
   - Add agent hooks (Claude Code / Codex / terminal hooks) feeding directly into `SessionSwitchboard`.
   - Build Scenario 2–4 on the DPAPI timeline: Context Resume ("where was I on project X?"), Commitment detection cascade + observed loop closure, and a lightweight system-tray / hotkey switchboard indicator.
4. **Layer 5 (Personal Models):** export verified `(observation, action, observed effect, outcome)` traces from `Compuse.AgentLoop` into a local eval-gated dataset.

Do not vendor CUA/UFO source. Do not add a silent mouse or focus fallback. Never store unredacted secrets or plaintext screen memory on disk.
