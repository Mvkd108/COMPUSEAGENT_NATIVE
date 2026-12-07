# Next steps

The reusable Windows foundation (filesystem, Notepad recipe, Cua Driver
adapter) is complete, reviewed, and qualified. The independent Track A + Track B
+ Track C review is done and every confirmed defect in scope was fixed, the
first Compuse-specific feature — `verify_after_action` — is implemented and
verified, and the verify-after-action correction/qualification slice is complete
(index narrowing-only, probe-based window identity, screenshot-space
coordinates with pinned adapter fixtures, true baseline-to-final transition
semantics, the `eng/verify-windows.ps1` harness, and a hosted CI gate) with the
full local Release suite green. Remaining work is application recipes,
reliability, routing policy wiring, and the pending real-driver qualification
lane.

1. Re-qualify `verify-after-action` live once `COMPUSE_CUA_DRIVER_EXE` points at
   the pinned `cua-driver.exe`: `eng\verify-windows.ps1` (with the env var set)
   runs the driver-gated suite; inspect the real click-tool schema and the
   serialized coordinate payload (legacy `pid`/`window_id` vs exact tagged
   target) and resolve the PENDING coordinate claim, then record the row in the
   qualification matrix.
2. Second application recipe behind the recipe catalog (for example a
   documented `IFileDialog`-based importer or Notepad "Save As" verification),
   keeping recipe-specific labels/IDs in the recipe and generic primitives
   generic.
3. Wire the routing policy into one operation end-to-end (documented API →
   Compuse semantic backend → UIA → Cua Driver background → visual →
   explicitly-permitted foreground) and record the chosen route in evidence.
4. Browser workflows against an existing signed-in profile only after a product
   decision authorizes `GrantExistingBrowserProfile`
   (`--grant existing-profile` is an explicit capability, never a default). The
   disposable driver-owned profile flow is already qualified.
5. Qualification matrix maintenance: record rows for File Explorer (Win32),
   Calculator (WinUI), Notepad (packaged, disposable only), Edge/Chrome
   (Chromium, disposable profile), and an Electron app when one is installed;
   mark unavailable rows "untested" rather than fabricating evidence.
6. M013/M019 release qualification and FINAL integrated-system review; the
   `eng/verify-windows.ps1` harness is the repeatable entry point.

Do not resume Hyper-V, GUI, cloud, networking, or UFO/Computer-Use-Agent
vendoring. Do not add a mouse or focus fallback. Do not copy Cua Driver
source; consume the pinned Windows binary through its public MCP interface.
Do not add a general LLM planner before the verify-after-action primitive is
further qualified against real Windows state.
