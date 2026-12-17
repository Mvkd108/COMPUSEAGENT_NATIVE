# macOS engineering and qualification log

## Iteration 1 — native AX and encrypted CLI stores

**Question.** Can the native backend observe and act on ordinary macOS and Electron windows, and do the three CLI stores use authenticated envelopes at rest?

**Sources opened.** Apple, macOS 26 SDK, [AXUIElement](https://developer.apple.com/documentation/applicationservices/axuielement_h), including attribute setters and individual failures in batch reads; Apple [NSWorkspace.runningApplications](https://developer.apple.com/documentation/appkit/nsworkspace/runningapplications), the list of running app instances; Electron's [Accessibility tutorial](https://github.com/electron/electron/blob/main/docs/tutorial/accessibility.md#macos), which specifies setting the application's `AXManualAccessibility` attribute. The existing Keychain design and platform routing are in [ADR 0032](../adr/0032-macos-keychain-storage.md).

**Change.** Request Electron accessibility on attach and add `SwitchApp` for one unambiguous, already-running regular application by executable name. Keep semantic handles and planned pointer windows from aliasing across a switch. Suppress AX value reads and block writes for password fields and payment fields identified by the existing payment-label cues. Add desktop qualification fixtures and a CLI-store fixture. See [ADR 0033](../adr/0033-macos-desktop-integration.md).

**Live, macOS 26.6.2, Apple Silicon.** Twenty debug backend snapshots per application, excluding startup and attachment:

| App | `observe_ms` p50 | p95 |
| --- | ---: | ---: |
| Calculator | 6.15 | 8.92 |
| Finder | 35.20 | 40.51 |
| TextEdit | 5.84 | 8.30 |
| Visual Studio Code 1.151.0 | 23.77 | 28.57 |

Calculator independently verified AX invoke, Quartz key, and Quartz click through its readout (dispatch 7.03, 2.07, and 55.97 ms respectively). The switch fixture observed Finder foreground with a new AX snapshot and rejected an old handle (1,106.83 ms including foreground and observation). VS Code exposed an AX document; this does not isolate the incremental effect of setting `AXManualAccessibility`. The isolated Chrome page verified AX focus (7.22 ms), set value (37.61 ms), toggle (9.54 ms), and a trusted press/move/release drag reflected in AX (91.06 ms). A stock HTML range control did not reflect a drag in the prior fixture; that control is not qualified. The Chrome fixture verified that a synthetic secure field and a payment-labeled field had no snapshot value and rejected writes. Fixture-only Chrome AX enablement is not part of product routing.

**Harness comparison.** Median p50 over three alternating runs per revision on the same machine (`d0da50a` → this iteration): synthetic two-step engine 146.25 → 144.96 µs, request build 29.04 → 29.08 µs, snapshot build 20.92 → 21.21 µs. These differences are within noise; the synthetic harness does not include native AX or input.

**Keychain.** Apple's [SecItemCopyMatching](https://developer.apple.com/documentation/security/secitemcopymatching(_:_:)) describes querying stored items; the existing [Keychain research](../research/macos-keychain.md) documents the standalone CLI's older file-based Keychain API. Inspection found that new saves for `config.json`, `world.json`, and `memory.json` already use authenticated, purpose-bound storage on macOS. Windows DPAPI and macOS Keychain have equivalent routing and legacy-read behavior, not interchangeable ciphertext. The live all-store test needs authorization for its executable: macOS presented a login-Keychain password prompt; the test was denied without entering anything and returned `OSStatus -128` before writing config. World and memory round trips and live timings are pending; no plaintext fallback file was created.

**Milestone commit.** `Qualify native macOS observation and action fixtures` on `devin/macos-12h`.

## Iteration 2 — capture parity and range drag

**Question and sources.** Can the native PNG paths share dHash and 4K crop semantics without a full extra image conversion? Apple's [SCScreenshotManager](https://developer.apple.com/documentation/screencapturekit/scscreenshotmanager) and macOS 26 SDK headers, the objc2-screen-capture-kit 0.3.2 binding, and Apple's [CGWindowListCreateImage](https://developer.apple.com/documentation/coregraphics/cgwindowlistcreateimage) availability were checked. The SDK marks CG capture obsolete in macOS 15. A supported comparison with the existing macOS 14 fallback cannot run on this macOS 26 VM.

**Change.** Both backends use the same Windows-compatible 64-bit dHash sampler, quantized luminance, native-pixel `CropMapping`, and normalized back-projection. macOS hashes and encodes one RGB-normalized raster in memory. The shared vectors cover RGB versus padded RGB, ties after quantization, and 3840×2160 geometry; real capture was qualified on Calculator, not on a physical 4K display.

**Live.** Calculator ScreenCaptureKit window PNG p50 was 81.55 → 63.05 ms (ten full captures per build, before and after, including AX checks and PNG encoding), at 230×408 pixels; encoded size was 36,141 → 30,524 bytes. This is a before/after comparison of the existing ScreenCaptureKit path, not a CG comparison. Native crop produced a 64×114 PNG. Chrome's HTML range changed from 20 to 80 in 88.71 ms as observed through AX; the fixture used a deterministic thumb size and started the pointer on the thumb. No drag dispatch changes were required.

**Milestone commit.** `Share native capture hash and crop semantics`.
