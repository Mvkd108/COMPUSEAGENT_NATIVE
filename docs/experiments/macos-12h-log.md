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

## PR #4 review round

- `8b27218`: macOS capture refuses a window when its AX snapshot flags a password or a payment-labeled editable field. A live Chrome fixture with a payment field and a neutral window title returned `PermissionDenied`. This guard depends on AX exposing the field; it is not a pixel classifier.
- `2be5032`: click and drag can produce evidence from a changed snapshot; switch requires observing the requested application in place of the original one. Engine tests distinguish changed observations from successful dispatch with no observed change.
- `f6c46b7`, `96b4433`: named capture gives the user three seconds to focus the app, unless explicitly overridden, and accepts any of the repeated `--app` values. Both behaviors are unit-tested.
- `ce33996`: the tray preflights or requests Screen Recording at startup and remains usable if permission is denied. Apple's [CGRequestScreenCaptureAccess](https://developer.apple.com/documentation/coregraphics/cgrequestscreencaptureaccess()) and macOS 26 SDK `CGWindow.h` expose the request separately from preflight. A clean first-launch prompt on an ungranted account was not tested.

## Iteration 3 — local macOS distribution qualification

**Question and sources.** Can the existing release recipe install a new local universal build and refuse a corrupted archive? Reviewed Apple's [Building a universal macOS binary](https://developer.apple.com/documentation/apple-silicon/building-a-universal-macos-binary), the macOS `lipo` and `codesign` tools, and the installer’s existing HTTPS-only curl invocation. The workflow already builds both slices, merges and signs them, and publishes `SHA256SUMS`; the installer already requires exactly one checksum for the archive. No workflow or installer changes were needed.

**Live result.** With a 14.0 deployment target, the warm release builds took 5.83 s (arm64) and 5.96 s (x86_64). `lipo` verified both slices, and strict ad hoc signature verification passed before and after installation. The archive contained `compuse`, `README.md`, and `install.sh` and was 5,122,996 bytes. The unmodified installer ran against that archive and its manifest with only the two download calls replaced by a local fixture shim. It printed `compuse-macos-universal.tar.gz: OK` and installed a byte-identical executable in 0.09 s; the installed arm64 slice ran `compuse tasks`. A mismatched archive printed `shasum: WARNING: 1 computed checksum did NOT match` and left no installed binary.

**Limits.** The HTTPS download and GitHub release publication were not exercised. Forced x86_64 execution returned `Bad CPU type in executable` on this arm64 host; the x86_64 slice was built and verified structurally, not run. The Keychain authorization blocker from iteration 1 remains open.

**Milestone commit.** `Record local universal macOS installer qualification`.

## Iteration 1 follow-up — live Keychain authorization

**Question and sources.** Can all three CLI stores complete a round trip through the login Keychain after the user authorizes the test executable? The storage design and Apple Security sources are in [macOS Keychain-backed persistence](../research/macos-keychain.md) and [ADR 0032](../adr/0032-macos-keychain-storage.md).

**Live result.** With a fresh `COMPUSE_HOME`, the login-Keychain dialog for the test executable was approved using **Always Allow**. `keychain_protects_all_cli_stores` passed. The fixture reloaded each store and verified that `config.json`, `world.json`, and `memory.json` used the authenticated envelope, did not contain the plaintext fixture marker, and could not be opened under the wrong storage purpose. Save-and-load took 8,914.85 ms for config (including interactive authorization), 5.15 ms for world, and 3.76 ms for memory.

**Milestone commit.** `Record live macOS Keychain store qualification`.

## Iteration 4 — dark companion drawer

**Change and research.** Set Dark Aqua on the existing non-activating floating panel, not globally; see the [desktop research note](../research/macos-desktop-parity.md). Cmd+Option+Space was tried with both shared and exclusive Carbon registration. Both raised Finder's search window as well as the drawer. Retained the existing Control+Option+Space to avoid stealing foreground focus; the requested shortcut is not qualified.

**Live.** Five synthetic Control+Option+Space presses opened the dark drawer while Calculator stayed frontmost. Key-down posting to on-screen window detection took 23.53–69.09 ms (p50 47.18 ms). The screenshot also showed the input focused without activating Compuse. This milestone covers the drawer only; voice, job watching and login handoff are not implemented here.

**Milestone commit.** `Use a dark appearance for the macOS companion drawer`.

**Voice follow-up.** The existing live fixture reported `say stop and reap ms: 0.08` after confirming the child was still running. This measures the existing stop primitive, not voice-start barge-in or audible latency. Apple on-device speech, the native audio tap, CPAL, and Whisper license constraints are recorded in the [desktop research note](../research/macos-desktop-parity.md); no voice-start workflow or STT latency was qualified.

## Iteration 5 — ScreenSpot macOS grounding

**Question and sources.** Does adaptive native-resolution crop refinement improve macOS grounding enough to justify an extra model call? Used the [ScreenSpot-v2 data card](https://huggingface.co/datasets/HongxinLi/ScreenSpot_v2) and the [ScreenSpot-Pro data card](https://huggingface.co/datasets/likaixin/ScreenSpot-Pro). Pro declares MIT; the v2 card did not declare a license in its metadata. No dataset assets were added to the repo.

**Method.** Ran `python scripts/screenspot_eval.py --dataset <dataset> --source macos --mode <raw|adaptive_zoom> --limit 30 --workers 2` against Fireworks `accounts/fireworks/models/deepseek-v4p1-flash`. Adaptive uses the harness's 0.36 crop fraction and a second call for small predicted boxes. Pro's second pair used `--offset 30`, holding out rows 30–59. Both modes parsed all rows in each pair. These are sample measurements, not full-split scores.

| Dataset and rows | Raw hits | Adaptive hits | p50 raw → adaptive | Prompt tokens raw → adaptive |
|---|---:|---:|---:|---:|
| ScreenSpot-v2, first 30 macOS samples | 27/30 (90.00%) | 27/30 (90.00%) | 870.0 → 983.9 ms | 31,099 → 40,590 |
| ScreenSpot-Pro, first 30 macOS samples | 12/30 (40.00%) | 16/30 (53.33%) | 1,866.5 → 2,544.5 ms | 32,779 → 63,221 |
| ScreenSpot-Pro, next 30 macOS samples | 12/30 (40.00%) | 13/30 (43.33%) | 1,891.4 → 2,475.5 ms | 32,793 → 62,185 |

**Decision.** The v2 modes traded one hit each. Pro had 10 gains and 5 losses across both paired samples (two-sided exact McNemar p=0.302); on holdout alone the gain was one hit at +584.1 ms p50 and about 90% more prompt tokens. The effect was not strong enough to justify a macOS default or product-code port. Retain existing capture and crop primitives without a new automatic refine route.

**Milestone commit.** `Record ScreenSpot macOS grounding comparisons`.

## Iteration 6 — browser live-test CI reliability

PR #4 Linux job `154605866717` failed with `Endpoint("io: Connection refused (os error 111)")` at the first DevTools attachment. It did not reach the navigation or redirect logic. A later unchanged Ubuntu job (`154610449537`) passed; the underlying process or port event was not captured in the failing job. See [browser startup research](../research/browser-backend.md).

The live test launcher now gives each browser a fresh profile, lets Chrome allocate the port atomically, and waits for a successful page attachment instead of probing a bare TCP socket and sleeping. All four concurrent live tests passed locally with Chrome 154.0.8037.93. Product browser code and the CI workflow are unchanged.

**Milestone commit.** `Wait for Chrome-owned DevTools endpoints in live tests`.

## Iteration 7 — independent voice shortcut

Added Command–Option–V dispatch and its menu action, while keeping Control–Option–Space for the drawer. See [ADR 0033](../adr/0033-macos-desktop-integration.md) for the Finder Search conflict and the decision not to override system shortcuts. Live Command–Option–V showed the voice status while Calculator stayed frontmost; no Finder Search window opened. App-local Finder move and Paste Style conflicts were not tested. The status explicitly says microphone capture is not available yet.

**Milestone commit.** `Register the macOS voice shortcut`.

**Next qualification blocker.** On this Mac VM, `system_profiler -json SPAudioDataType` reported no CoreAudio devices and AVFoundation reported no default audio input. The live AVAudioEngine versus CPAL comparison and concurrent-recording timings require a real or host-provided input device; no recorder choice was made from the no-device result.

## Follow-up — verify the foreground app, not the snapshot target

The Windows UIA backend can retarget to a background window after activation fails. Require an independently observed foreground executable change for `switch_app` evidence. The regression fixture retargeted the snapshot to the requested app, kept the previous app foreground, and finished indeterminate. The live macOS fixture observed Visual Studio Code switch to Finder in **1,099.01 ms**, including AX snapshot and foreground checks (earlier iteration: **1,106.83 ms**). The Windows backend cross-checked for x86_64 MSVC; Windows runtime was not exercised.

The same-machine synthetic two-step harness reported **143.92 → 170.50 µs** p50; the second run overlapped compilation and live GUI checks, and the harness does not issue `switch_app`. This pair does not isolate a regression or measure Windows switch latency.

**Milestone commit.** `Verify app switches against the actual foreground app`.

## Job Watches

The tray accepts `watch: <text>` and the Windows alias `wait: <text>`. It polls the application that was in front at submission, using case-insensitive window-title and filtered AX matching. The Windows cadence is 1.5 seconds for up to ten minutes. A live Calculator watch showed `Detected "Calculator"!` in the drawer while Calculator remained frontmost. This checked the title match and drawer update, not notification visibility or speech playback.

**Milestone commit.** `Add macOS companion Job Watches`.

## Login Handoff

The macOS CLI uses a native alert for credential confirmation with `--gui-confirm`. A local probe rendered the three choices, selected manual sign-in, switched back to Calculator, and returned `approved=true` only after Continue. No credential field or password manager was used. The user operates their own password manager rather than Compuse injecting an assumed browser-extension shortcut.

**Milestone commit.** `Add native macOS Login Handoff`.

## Voice shortcut on Dvorak

The tray resolves the startup layout's V key using TIS and Unicode translation. With Dvorak selected, a live Command–Option event on physical keycode 47 opened the voice status while Calculator stayed frontmost. The fallback and non-ANSI mapping are unit tested. Restart the tray after changing input sources.

**Milestone commit.** `Resolve the voice shortcut using the startup keyboard layout`.

## Microphone and screen capture on a loopback device

Installed BlackHole 2ch 0.7.1 on the test VM only. After restarting coreaudiod it appeared as the default 48 kHz two-channel input and output. Recorded `afplay` of the same `say -o` clip in five interleaved trials per backend. Both Rust prototypes requested 1,024 frames. CPAL delivered 1,024 frames per callback; AVAudioEngine via objc2 delivered 4,800. Each trial captured a foreground Calculator PNG while recording.

| Median, five trials | CPAL 0.18.2 | AVAudioEngine via objc2-avf-audio 0.3.2 |
| --- | ---: | ---: |
| Startup to first input callback | 85.67 ms | 256.48 ms |
| Playback process launch to first input block above RMS 0.01 | 150.88 ms | 203.69 ms |
| Screen capture (attach through PNG encode) | 64.29 ms | 72.71 ms |

The playback timing includes process and output startup; it is not voice-onset latency. CPAL reported two transient buffer errors in one trial, which still passed the audio and PNG checks. These are comparative measurements on a virtual loopback, not physical-mic or echo-cancellation qualification. Adopted CPAL in ADR 0033; the voice shortcut now captures four seconds in memory and starts a foreground PNG capture concurrently. Neither artifact is uploaded or persisted.

**Milestone commit.** `Capture macOS microphone audio and screen concurrently`.

## Job Watch review — static text

Kept read-only AXStaticText values in the filtered snapshot so Job Watches can match text without an AX title. Retained password and payment guards. A live Chrome fixture observed a titleless static label in 81.19 ms, including attach; the live sensitive-field and visual refusal fixtures passed.

Job Watch status and completion now survive hiding and showing the drawer. A generation test covers completion after the drawer is toggled and supersession by a new request. The ten-minute timeout was not waited out interactively.

## Voice-start barge-in

Starting push-to-talk stops and reaps Compuse's managed `say` before opening the input. The first input block above the RMS threshold also interrupts any speech started while listening. The live BlackHole fixture suspended its owned `say` so its output could not trigger the detector, then played the synthesized voice fixture on the loopback. The timestamp of the first qualifying captured block to child reap was **21.94 ms**; individual sample onset is not resolved within that 1,024-frame block.

**Milestone commit.** `Interrupt owned speech at voice start`.

## RMS-driven Voice Orb

The transparent, click-through AppKit panel stays above the companion while recording. It draws the orb from current mono RMS and updates on the main queue at most 30 times per second. In live BlackHole tests the orb was visibly larger during `afplay` of synthesized speech than during silence; Calculator remained frontmost in both.

**Milestone commit.** `Show an RMS-driven macOS Voice Orb`.

## Offline macOS transcription

Apple Speech's on-device request failed with “Siri and Dictation are disabled”; see the [research note](../research/macos-desktop-parity.md) for the API and model sources. The tray now uses a local Whisper GGML model when configured. The BlackHole fixture played a synthesized `say -o` clip into CPAL, captured three seconds of virtual loopback audio and verified the expected phrase. Cold model load plus CPU inference took **474.40 ms** for tiny.en; this excludes recording and does not represent physical microphone performance.

**Milestone commit.** `Transcribe macOS voice input with a local Whisper model`.

## Distinguish AX labels from payment inputs

Apple's macOS SDK defines `AXStaticText` and `AXTextField` as separate roles and `AXSecureTextField` as a subrole. A read-only “License expiration date” label must not block window capture or be hidden from Job Watches just because it contains a payment-related phrase. Apply the same role-aware field check for snapshots and action hit testing. Secure fields remain protected regardless of label, and known payment fields are still withheld before reading AXValue.

**Milestone commit.** `Keep read-only AX labels visible to Job Watches`.

## Restore the Chrome live fixture's command timeout

PR #4 Ubuntu job `154622908496` attached to Chrome but failed on the navigation fixture's first `navigate()` with `Socket("IO error: Resource temporarily unavailable (os error 11)")`. The startup retry introduced in `edfcafb` also reduced the attached WebSocket read and write timeouts from ten seconds to one: `BrowserBackend::connect` passes the same timeout to the DevTools discovery request and to `Connection::open`. Restore the old command budget without changing product defaults or dropping the startup readiness checks. The failing navigation test passed with the one-second budget locally; the exact slow DevTools command in CI was not instrumented.

**Milestone commit.** `Restore the Chrome live fixture command timeout`.

## Voice and interactive-control review

Payment and credential cues remain protected for interactive controls, including combo boxes, pop-up buttons, radio groups, and steppers. Plain read-only labels remain eligible for capture. A separate Chrome fixture for card summaries exposed duplicate editable AX copies; do not consider read-only payment-summary filtering qualified.

Whisper now selects automatic language detection from the loaded model's multilingual capability, not its filename. For English-only models it retains the existing English default. `whisper-rs` 0.16.0 accepts a null language to detect then transcribe; its underlying `detect_language` flag returns after detection instead.

The live BlackHole fixture matched synthesized French with tiny in **340.44 ms** and English with tiny.en in **216.63 ms** (cold load and recognition, excluding capture).

## Fail closed on payment summaries

Apply payment cues independent of AX role. Standalone expiry wording is not a cue. The Apple AX value documentation distinguishes an element's value from its label; titleless static text can carry the entire label in AXValue, so inspect that text locally and omit it when it identifies payment. If a window has a sensitive element, skip the entire Job Watch poll and refuse visual capture. Chrome can echo the same text through a separately mapped Edit element, so skipping only the marked element would leave a second matching route.

## Finder snapshot hill-climb

Apple's [AXUIElementCopyMultipleAttributeValues](https://developer.apple.com/documentation/applicationservices/1462051-axuielementcopymultipleattribute) returns several attributes in a single request. The baseline already batches each node. A three-second process sample of the multi-app fixture showed 1,039 samples in the batch call's main path, 1,033 of those waiting in `mach_msg2_trap`. Rather than lower the depth or node budget (which could hide actionable or sensitive elements), request position and size with the root window's existing batch. Keep the revalidation query at dispatch. This removes two AX messages per focused-window snapshot without changing traversal or value coverage.

Three runs per build, 20 Finder snapshots per run, on the same VM: baseline p50s **31.69 / 35.49 / 35.52 ms**, candidate **32.75 / 33.25 / 36.01 ms**. Median run p50 **35.49 → 33.25 ms**; median run p95 **48.89 → 40.89 ms**. Runs were sequential, not interleaved, so the magnitude is noisy. The Calculator, Finder, TextEdit and VS Code observation and switch fixture passed all six runs.

## Expanded ScreenSpot macOS grounding

Use the same benchmark sources and Fireworks model as iteration 5. Run `python scripts/screenspot_eval.py --dataset <screenspot-v2|screenspot-pro> --source macos --limit <9999|120> --mode <raw|grid> --workers 2`. The v2 command exhausts the full 147-row macOS split; Pro uses the first 120 rows of the harness's round-robin app ordering (604 available). The grid overlay is a single-call alternative to adaptive crop refinement. Each paired run used the same row IDs and parsed every reply.

| Dataset | Raw | Grid | p50 raw → grid | Prompt tokens raw → grid |
|---|---:|---:|---:|---:|
| ScreenSpot-v2, full macOS split | 131/147 (89.12%) | 133/147 (90.48%) | 994.2 → 1,137.8 ms | 146,058 → 148,410 |
| ScreenSpot-Pro, 120 macOS rows | 52/120 (43.33%) | 44/120 (36.67%) | 2,933.4 → 2,312.4 ms | 131,225 → 133,145 |

Grid changed six misses to hits and four hits to misses on v2 (two-sided exact McNemar p=0.754), with a 144 ms p50 cost. Pro traded five gains for 13 losses (p=0.096); its latency improvement did not offset the lower accuracy. Modes ran sequentially rather than randomized, so latency is descriptive. Do not adopt the grid in the product.

**Milestone commit.** `Record expanded macOS ScreenSpot baselines`.

## macOS quick-start documentation

Document the release checksum path and source-build prerequisites, terminal permission attribution, Keychain authorization, the actual drawer and voice shortcuts, and the distinction between the local voice transcript and a provider-backed screen question. Cross-checked the instructions against `scripts/install.sh`, the universal release workflow, and the tray menu. The existing local installer fixture contains both architectures; no new release was published.

**Milestone commit.** `Document macOS setup and companion shortcuts`.

## Role-aware payment and credential classification

Replace role-blind keywords with the shared field classifier described in [ADR 0033](../adr/0033-macos-desktop-integration.md). Live Chrome allowed capture and Job Watch matching for the license expiration label and a window titled “SD Card” containing “Add card” and “Pin message” buttons. It withheld bare “Expiration date” and “CVC2” input values, refused their capture, and refused capture and Job Watch matches for the static card summary. The separate Chrome edit, toggle, drag and sensitive-action refusal fixture also passed.

The native observation harness ran 20 snapshots per app. Relative to the median of the previous three runs of the focused-window batching build, p50/p95 in ms were: Calculator **5.71/8.38 → 6.81/8.54**, Finder **33.25/40.89 → 31.71/40.68**, TextEdit **5.50/8.86 → 5.34/7.99**, and VS Code **28.39/36.12 → 29.14/41.00**. This is one candidate run, not an interleaved comparison; it does not isolate the classifier's timing effect.

**Milestone commit.** `Classify sensitive desktop fields by role and tokens`.

Follow-up review: recognize card-number abbreviations on inputs. Treat expiry-only input labels as sensitive unless they contain a non-payment qualifier and no payment cue. The four live Chrome capture and watch fixtures passed, including withholding abbreviated card-number fields and allowing an editable license expiry field. Only local label matching changed; no AX requests were added.

## App-switch dispatch hill-climb

The 30 ms act budget is missed most severely by the native VS Code → Finder switch. Split dispatch from the following verified AX observation in the fixture. Three baseline runs measured **1,025.25 / 1,018.75 / 1,027.44 ms** dispatch and **1,095.33 / 1,096.80 / 1,106.30 ms** total; the switch itself, not the following snapshot, dominates. A 1 ms process sample captured 622 frames through foreground restoration, 617 inside AppKit's activation request waiting on an NSCondition.

Apple's [NSRunningApplication.activate(from:options:)](https://developer.apple.com/documentation/appkit/nsrunningapplication/activate(from:options:)) and macOS 26.5 SDK header describe cooperative activation and say that even an accepted request does not prove foreground activation. Tested an explicit current-app sender on macOS 14+, retaining the original activation as fallback and always checking the observed foreground PID. Three candidate runs measured **1,037.94 / 1,031.01 / 1,032.54 ms** dispatch and **1,118.79 / 1,119.53 / 1,109.06 ms** total. Both builds verified all three switches, including stale handle rejection. The prototype did not improve latency and is not retained; the split timing remains in the harness. Opening the app again through NSWorkspace was not tested because it could send a reopen event or launch another instance rather than only switch the existing app.

Review follow-up: date placeholders and numeric date components no longer count as expiry qualifiers. An abbreviated card number is exempt only when the card has a known non-payment qualifier and no explicit payment cue. The same Chrome fixture checked that an editable membership card number remains watchable and capturable while an expiration field with `MM/YYYY` is withheld.

A format is not itself evidence of expiry: require an expiry term (including “valid thru” or “good thru”) or payment context. Live Chrome permitted an editable `Date (DD/MM/YYYY)` and withheld `Exp. MM/YY` and `Expiration date (MM/YYYY)`.

## ScreenSpot-Pro: reason about control edges before choosing a point

[Research](../research/hybrid-visual-grounding.md): dense interfaces put small controls inside much larger toolbars and panels. Test a one-call raw prompt variant, without a grid, crop, coordinate format change, or extra request. Append to the harness system prompt:

> Identify the smallest visible interactive control matching the requested label or icon, not its surrounding panel or toolbar. Estimate its left, right, top, and bottom edges before returning the midpoint; for repeated icons use nearby labels or layout named by the instruction to disambiguate.

Use `scripts/screenspot_eval.py --dataset screenspot-pro --source macos --mode raw --limit 120 --workers 2` and the same Fireworks model as before. Repeat both modes concurrently on the first 120 rows and then on the disjoint 120-row holdout (`--offset 120`); each pair used identical row IDs and all responses parsed. Concurrent evaluation needed a prewarmed image cache after the initial holdout attempts raced on incomplete cache files. No program changes were required to recover.

| Pair | Raw accuracy | Edge prompt accuracy | Gains / losses | p50 raw → edge | Prompt tokens raw → edge |
|---|---:|---:|---:|---:|---:|
| Original 120 rows, historical raw | 52/120 (43.33%) | 53/120 (44.17%) | 11 / 10 | 2,933.4 → 1,481.7 ms | 131,225 → 137,585 |
| Same 120 rows, concurrent repeat | 46/120 (38.33%) | 50/120 (41.67%) | 11 / 7 | 1,562.8 → 1,601.2 ms | 131,225 → 137,585 |
| Next 120 rows, concurrent holdout | 45/120 (37.50%) | 47/120 (39.17%) | 7 / 5 | 1,587.7 → 1,621.7 ms | 131,162 → 137,522 |

Exact two-sided paired McNemar p-values were **1.000 / 0.481 / 0.774**. Every point estimate favored the edge prompt, but the small gain was not decisive: on the first 120 rows raw itself varied by six hits, the holdout gained only two, and the prompt adds 53 tokens per request with no latency gain in the concurrent comparisons. Keep raw unchanged. The first latency comparison is not a controlled speed measurement.

Review follow-up: standalone month/year placeholders are the narrow exception to the generic date-format rule. Numeric tokens never establish a date format. Live Chrome withheld `MM/YY`, `MM/YYYY` and `MM / YY`, while `Billing Address Line 1` remained capturable and watchable.

## Live tray qualification: stored-key answer and real Job Watch timeout

Qualify the existing paths without changing their timing or injecting a fake provider. Apple's [NSPanel](https://developer.apple.com/documentation/appkit/nspanel) documents the separate panel window used by the drawer; the [Fireworks Chat Completions reference](https://docs.fireworks.ai/api-reference/post-chatcompletions) documents image content in a chat request. Checked the tray's provider lookup, stored configuration fallback, 600 s deadline, 1.5 s poll interval, and retention of pending watch updates across panel visibility changes.

- **Ask Screen.** Saved only a Fireworks key in an isolated encrypted `COMPUSE_HOME`. Started the tray with both provider environment variables unset. Calculator remained frontmost; the drawer returned **0**, matching its display. The provider-success log reported **230×408**, **29.8 KB PNG**, and **75.2 ms capture**. The answer was visible within **3.46 s** of the start of the UI action batch, including typing and screenshot overhead; provider-only latency was not measured.
- **Job Watch.** Submitted an absent token while Calculator was frontmost, saw the live “Watching” status, and hid the drawer. Reopening after the normal ten-minute deadline showed “Timed out waiting for” the same token. Submission batch start was **20:35:51.756 UTC**, and timeout screenshot was taken by **20:45:59.322 UTC** (**607.57 s upper bound**, not a measurement of the exact timeout transition). No shortened timer or mocked watch was used.

## Review follow-up: split and abbreviated expiry fields

Recognize single-letter month/year placeholders and split card expiry labels, retaining the known non-payment card qualifiers and the exemption for unqualified full-date formats. The shared classifier applies to editable inputs only for these cues. The Chrome fixture exercises `Exp. M/YY` and `Card Month` for both capture refusal and Job Watch withholding.

Review follow-up: a day component distinguishes full dates from month/year placeholders; only explicit expiry language can make a full date an expiry field. Billing and payment alone do not establish expiry for date formats. The live Chrome fixture allows `Billing Date (M/D/Y)` and withholds `Exp. M/D/Y`.

Review follow-up: recognize expiry phrases such as `Valid Until (DD/MM/YYYY)` on inputs, including gift cards. Whole-token matching preserves ordinary billing dates, and the existing qualifier rule keeps a passport validity date non-sensitive. The live Chrome fixture verifies that a bare `Valid Until (DD/MM/YYYY)` input is withheld from capture and Job Watch.

## App-switch request alternatives

Three interleaved VS Code → Finder trials per request. Measure the time until the request returns and separately until the Process Manager reports the target PID. This isolated request probe is not the full backend fixture.

| Method | Median request return | Median observed foreground | Foreground PID |
|---|---:|---:|---:|
| AppKit default | 1,012.49 ms | 1,028.20 ms | 3/3 |
| `AXFrontmost=true` | 18.41 ms | 18.48 ms | 3/3 |
| `AXRaise` | 15.95 ms | No change within 1,600 ms | 0/3 |
| AppKit all windows | 1,016.00 ms | 1,031.08 ms | 3/3 |
| AppKit ignoring other apps | 1,011.47 ms | 1,026.56 ms | 3/3 |
| AppKit dispatched to worker | 0.02 ms to enqueue; 1,012.80 ms to return | 1,028.60 ms | 3/3 |

The isolated AX request probe saw Finder foreground in all three runs; one immediate post-request snapshot did not meet its additional (>5 elements and foreground) assertion. A separate cooperating foreground AppKit fixture → Finder (not VS Code) verified 3/3 both ways: median foreground latency **29.02 ms** with the default request and **25.04 ms** with yield followed by cooperative activation. The CLI does not own the foreground source app, so the yield result is not an applicable alternative.

Adopt the AX request only for app switches, with a 50 ms foreground check and the existing AppKit fallback. In the full native/Electron backend fixture all three switches verified Finder's foreground PID and AX identity and rejected stale handles. Previous full-path dispatch **1,025.25 / 1,018.75 / 1,027.44 ms** became **6.40 / 9.49 / 6.70 ms**; foreground plus AX total **1,095.33 / 1,096.80 / 1,106.30 ms** became **91.55 / 109.62 / 93.16 ms**. The three trials are not a population p95 and the fallback was not forced live.

## Voice hotkey to first offline transcript

Question: can the tray show the same transcript sooner without shortening the four-second recording? The `whisper-rs` 0.16.0 sources `whisper_ctx.rs` and `whisper_ctx_wrapper.rs` separate model creation from decoding and permit moving the context between threads. Prototype loading the configured model on a worker after the first CPAL block and joining it before recognition. This keeps the same PCM, model, decoder and on-demand lifetime. An always-warm model would trade latency for persistent memory; silence-based endpointing could remove hundreds of milliseconds on short utterances but could also cut off a mid-sentence pause. Neither was tested here.

Post the real Command–Option–V chord and play the same 2.51 s synthesized clip 250 ms later into BlackHole 2ch (virtual loopback, not a physical microphone). Time from event posting until the tray sets its result label on the AppKit main queue, using a temporary probe that records timestamps and checks that the phrase was recognized, not the transcript itself. Use the same local `tiny.en` model and foreground Calculator for both builds.

| Build | Hotkey to transcript, five trials | Median | Expected phrase |
|---|---|---:|---:|
| Sequential model load | 4,392.04 / 4,252.51 / 4,256.83 / 4,272.67 / 4,235.33 ms | 4,256.83 ms | 5/5 |
| Load during recording | 4,296.23 / 4,222.97 / 4,229.74 / 4,228.24 / 4,243.97 ms | 4,229.74 ms | 5/5 |

Median savings were **27.09 ms (0.64%)** in sequential trial groups; this small result does not justify another worker and overlapping memory allocations. Keep the product path unchanged. The dominant latency is the fixed four-second recording, not key delivery (2.26–7.12 ms in these runs). The probe measures label update, not pixel presentation, and one synthetic clip does not qualify natural speech or pauses.

## Voice endpointing with the existing activity detector

Use the barge-in RMS threshold with 150 ms minimum voiced audio, 600 ms trailing silence, and the same four-second cap. Repeated the same 2.51 s clip, local `tiny.en`, BlackHole virtual loopback, foreground Calculator and actual Command–Option–V event as above. The temporary probe compared the complete expected transcript ignoring case and outer punctuation, without logging transcript text.

| Build | Hotkey → transcript, five trials (ms) | Median | Correct |
|---|---|---:|---:|
| Fixed four seconds | 4,375.28 / 4,254.81 / 4,261.24 / 4,251.87 / 4,244.53 | 4,254.81 ms | 5/5 |
| Endpointing | 3,609.35 / 3,622.04 / 3,634.30 / 3,683.48 / 3,633.34 | 3,633.34 ms | 5/5 |

Keep endpointing: **621.47 ms (14.6%)** lower median on this fixture. Unit tests cover leading silence, short noise, a sub-threshold pause duration, and the exact endpoint without shortening the recorder cap. No physical microphone or spontaneous speech was tested; longer pauses can end an utterance before the cap.

## Finder observation: remove per-snapshot allocations

Sampled the Finder-only live probe for two seconds; on the main snapshot stack, 1,126 of 1,200 samples were in the Mach wait beneath the batch AX call. Avoiding the calls by reducing tree coverage or batching sensitive values before classification is not safe. The candidate reuses the Core Foundation names for the focused window and value attributes, iterates AX child arrays without an intermediate vector, and moves owned metadata into the result without cloning it. Traversal and value-read guards are unchanged.

Alternated isolated test binaries on the same Mac, 120 timed snapshots of Finder's Applications window per run, excluding the warm-up snapshot and fixture assertions. Each run checked foreground identity and stable role/depth/sensitivity/value-presence shape for all 186 nodes without logging labels or values.

| Build | p50 by run (ms) | p95 by run (ms) | Median run p50 / p95 (ms) | Successful snapshots |
|---|---|---|---|---:|
| Baseline | 31.57 / 31.31 / 34.95 | 38.36 / 38.98 / 41.76 | 31.57 / 38.98 | 360/360 |
| Candidate | 31.17 / 30.98 / 34.96 | 35.95 / 37.69 / 41.47 | 31.17 / 37.69 | 360/360 |

Keep the candidate: p95 improved in each adjacent pair and median run p95 fell **1.29 ms (3.3%)**. Both builds were inside the 40 ms p50 / 120 ms p95 budget. This is a small local result with overlapping run ranges, not a cross-machine speedup claim. To repeat, run `cargo test -p compuse-macos --locked --lib finder_observe_latency_probe -- --ignored --nocapture --test-threads=1`.

## Voice endpointing: preserve quieter continuation

After RMS onset, use a lower release threshold (5% of peak RMS, bounded to 0.002–0.005) while retaining the same silence duration, speech guard, and cap. A unit test supplies 150 ms at 0.1 RMS followed by 800 ms at 0.008 RMS; the detector must remain active until the next 600 ms of silence.

The same Command–Option–V probe, BlackHole clip, and local `tiny.en` model yielded **3,698.63 / 3,621.28 / 3,619.96 / 3,615.55 / 3,626.33 ms**, median **3,621.28 ms**, correct **5/5**. This remains **633.53 ms (14.9%)** below the fixed-window median. The 12.06 ms difference from the first endpoint build is not an independent win; the purpose is preserving quiet speech. The live clip was unchanged, and quiet continuation was tested synthetically, not with a physical microphone.

## Whisper decode only: CPU thread tuning

On the 12-core virtual M4 Pro, converted the same 2.51 s synthesized loopback clip to 16 kHz mono float PCM and fed identical samples to every run. The timer surrounds only Whisper `state.full` (encoder and decoder inference), excluding recording, conversion, model load, state creation, and transcript extraction. Rotated trial order and checked the complete expected word sequence, ignoring punctuation and case. An initial recapture-based probe did not pass the exact transcript assertion; the decode-only experiment deliberately uses identical file-decoded input instead of adding live audio variability.

| Threads | Five trials (ms) | Median (ms) | Correct |
|---|---|---:|---:|
| Default (4) | 125.99 / 133.00 / 134.92 / 118.22 / 126.19 | 126.19 | 5/5 |
| 2 | 186.01 / 180.45 / 180.82 / 184.02 / 184.21 | 184.02 | 5/5 |
| 8 | 133.37 / 119.51 / 151.75 / 137.35 / 130.36 | 133.37 | 5/5 |

Keep default threading. These five repetitions test consistency on one clip, not general accuracy. The probe can be repeated after converting the AIFF with `ffmpeg -i "$clip" -ac 1 -ar 16000 -f f32le "$pcm"`: set `COMPUSE_WHISPER_PCM` to the PCM file and `COMPUSE_WHISPER_MODEL` to local `tiny.en`, then run `cargo test -p compuse-macos --locked --lib whisper_decode_thread_probe -- --ignored --nocapture`.

## Quartz pointer dispatch: split click and drag pacing

Pointer dispatch was the largest measured native budget miss: three 20 ms sleeps alone exceed the 30 ms p95 budget for drag. A process sample during the Chrome fixture found 46 samples waiting in the two sleep sites of `MacBackend::mouse`. A uniform 5 ms candidate verified the Calculator click but timed out waiting for Chrome's trusted drag-pad state change. Keep the split candidate: 5 ms after the move and between ordinary click events, 20 ms between pressed drag events. Posting route, hit validation, and window rechecks are unchanged.

Twenty alternating paired live runs on the same VM, with nearest-rank p95. Dispatch starts at the confirmed backend action; verification is the subsequent AX-observed effect, not the Quartz return value. Chrome verification p95 (excluding dispatch) was 75.23 → 75.03 ms for the pad and 26.54 → 25.74 ms for the range.

| Action / target | Baseline p50 / p95 (ms) | Split p50 / p95 (ms) | Verified baseline → split |
|---|---:|---:|---:|
| Calculator click | 53.91 / 59.80 | 18.80 / 20.98 | 20/20 → 20/20 |
| Chrome trusted pad drag | 84.04 / 92.07 | 64.57 / 76.00 | 20/20 → 20/20 |
| Chrome HTML range drag | 81.36 / 87.49 | 60.38 / 69.93 | 20/20 → 20/20 |

Click met the 30 ms p95 budget on this fixture; drag remains above it. Other apps and a physical multi-display system were not qualified. Repeat the existing ignored `calculator_snapshot_ax_press_keyboard_and_mouse` and `chrome_fixture_edit_toggle_drag_and_sensitive_refusal` tests serially with `--nocapture`, putting Calculator in front before its test.

## Quartz drag: retain the final delivery interval

The existing drag already posts a single pressed move (`LeftMouseDragged`) between down and up, so there is no extra interpolation to remove. Dropping that event would turn the sequence into a down/up, and skipping the unpressed cursor move would change the pre-press hover and hit validation. Instead, tested removing 15 ms from the last wait: 20 ms after down, then 5 ms after the single pressed move, without changing event types, hit validation, or window checks.

| Fixture | Current: dispatch p95, verified | Short last wait: successful-only dispatch p95, verified |
|---|---:|---:|
| Chrome drag pad | 70.52 ms, 20/20 | 52.12 ms, 18/20 |
| Chrome range slider | 63.87 ms, 20/20 | 48.45 ms, 18/20; two not reached |
| Finder icon drop | 103.63 ms, 20/20 | No comparable p95; five verified before the next icon lookup timed out |

The two Chrome failures were timeouts waiting for the trusted pad effect, so those trials did not exercise the range slider. Finder dropped a filesystem alias into the fixture folder rather than moving the source; the corrected fixture checked the created entry, with the initial artifact independently identified as a macOS alias. It does not qualify Finder file moves. Rejected the candidate because the pad did not verify 20/20, regardless of successful-only latency; retained both 20 ms drag waits and shipped no dispatch change.

## In-memory capture: reject batched window metadata

Capture has no standalone budget in `docs/performance.md`; this probe measures the window-capture portion of the visual path. The baseline sample found 747 caller frames waiting for the capture result and 300 in the accessibility snapshot check. The prototype batched the fresh title, position and size reads up front and after capture, kept the full sensitive-content check and window-scoped ScreenCaptureKit request, and compared AX window identity across those stages. Do not skip the security snapshot or replace window capture with a display crop.

Four paired runs of 40 timed Calculator PNGs each after a warm-up capture, with the same VM and 400 px width cap. All captures had valid PNG signatures and the same dimensions and dHash as their run's warm-up frame.

| Build | Run p50s (ms) | Run p95s (ms) | Median run p50 / p95 (ms) | Verified |
|---|---|---|---|---:|
| Current | 35.58 / 33.82 / 34.14 / 34.53 | 44.30 / 38.75 / 39.81 / 40.29 | 34.34 / 40.05 | 160/160 |
| Batched metadata | 34.27 / 35.76 / 36.28 / 34.21 | 41.29 / 41.71 / 46.15 / 43.82 | 35.02 / 42.77 | 160/160 |

Reject the prototype; no capture behavior change. This is warm repeated capture, not a comparison to prior one-shot measurements. Repeat with Calculator frontmost and `cargo test -p compuse-macos --locked --lib calculator_capture_latency_probe -- --ignored --nocapture`.

## Tray process readiness and idle resources

Apple M4 Pro VM, macOS 26.6.2, native arm64 release binaries with the same configured tray environment. Timed ten fresh process spawns per build, without flushing system file caches, to a temporary marker dispatched on the main queue after hotkey/menu setup and entry into the AppKit event loop. After the tenth launch, allowed two seconds to settle, then sampled `ps` RSS every five seconds for 60 seconds and divided the change in cumulative process CPU time by elapsed wall time. Measurements below are from isolated runs without opening the drawer; `ps` rounds CPU time to centiseconds. Other exploratory runs had overlapping activity and are excluded.

| Metric | Budget | Eager drawer and orb | On-demand drawer and orb |
|---|---:|---:|---:|
| Start p50 / p95, ms (n=10; nearest-rank p95 is max) | ≤ 50 ms | 142.72 / 160.72 | 98.30 / 101.41 |
| Idle CPU (60.02 s) | ≈0% | 0.00% measured | 0.00% measured |
| Idle RSS median / max, MiB | ≤ 30 MB | 50.38 / 50.38 | 38.00 / 38.00 |

Cold start was the largest proportional miss. Defer AppKit panel/view construction rather than changing permission timing or the already on-demand voice/capture paths. Kept the change: start p50 fell 31% and untouched idle RSS fell 25%, though both remain above budget. This does not bound RSS after first use. Five drawer opens per build passed without changing foreground; hotkey-to-window p50 was 35.79 → 31.88 ms, but the first open was 60.67 → 87.50 ms in those individual trials, consistent with moving work to first use. A separate first-use voice run (without previously opening the drawer) matched the expected phrase via the existing BlackHole virtual loopback and local Whisper model. No physical microphone or live provider was required.

## VS Code post-activation AX observation

VS Code 1.151.0 on the same VM. Use `cargo test -p compuse-macos --locked --lib vscode_observe_latency_probe -- --ignored --nocapture`. After activation and a warm-up with an AX document present, the probe times 20 snapshots and checks foreground PID, node count, and the actionable element records against the warm-up in each run. “Actionable” means nonempty backend capability flags; this probe does not execute each action.

| Build | p50 / p95, ms | Stable snapshots | Nodes | Actionable |
|---|---:|---:|---:|---:|
| Current traversal | 31.28 / 35.78 | 20/20 | 403 | 400 |
| VS Code only, depth cap 8 | 1.02 / 1.16 | 20/20 | 15 | 12 |

The baseline meets the 40/120 ms targets. The depth histogram showed actionable nodes through depth 36 with 388 below the proposed cutoff. The candidate dropped exactly that many and was rejected despite its faster timing. No role pruning was attempted because container roles do not establish descendant safety. Retain the probe, not the cap. One editor state does not characterize all VS Code workspaces or Electron apps.

## Tray startup phase profile and deferred provider lookup

Same M4 Pro VM and native arm64 release configuration as the tray resource run. Temporary stderr markers bounded each operation from process spawn through the first main-queue callback inside the AppKit loop. Time and memory were separate passes: ten launches per run with markers only for timing, and ten with a handshake at each marker to read `ps -o rss` before continuing. The table uses the middle of three timing-run medians and the median RSS level at each listed boundary. RSS differences are not exclusive allocation sizes: the metric includes shared resident pages, and paused runs can settle asynchronously. A separate `DYLD_PRINT_LIBRARIES` / `DYLD_PRINT_INITIALIZERS` trace saw AppKit, CoreAudio, ScreenCaptureKit and Accelerate loaded; launch-to-`main` includes process creation and Rust startup, so it bounds dyld cost rather than measuring individual frameworks.

| Phase (no config file) | Elapsed p50, ms | Cumulative RSS after phase, MiB |
|---|---:|---:|
| Spawn to Rust `main` | 6.18 | 9.42 |
| Provider presence probe | 0.04 | 9.53 |
| Screen Recording access check | 7.20 | 11.29 |
| `NSApplication.sharedApplication` | 26.12 | 25.31 |
| Accessory activation policy | 0.50 | 25.34 |
| Create status item | 43.30 | 31.59 |
| Obtain button and set title | 4.53 | 32.58 |
| Register hotkeys | 5.96 | 35.21 |
| Enter AppKit loop to readiness marker | 11.80 | 36.14 |

Status-item construction was the largest timed phase without a config; AppKit initialization had the largest measured RSS step (+14.02 MiB). Tested a 72-point fixed item versus the dynamic width, alternating 3 runs of 10 fresh launches per variant. Dynamic readiness p50s were 107.65 / 109.63 / 105.66 ms; fixed was 109.77 / 113.41 / 97.94 ms. Median of the per-run readiness p50s was 107.65 → 109.77 ms, and median of the per-run item-creation p50s was 43.30 → 46.58 ms. Rejected; keep the existing status item.

In the configured fixture with provider environment variables unset, the eager check did not finish within a 10-second watchdog and the SecurityAgent process appeared. A separate `sample` run placed all 691 collected main-thread samples in the startup config read, waiting for Security Server below `SecKeychainFindGenericPassword`. No authorization prompt was accepted or bypassed. The candidate skipped that eager probe and reached readiness **10/10** in 109.42 ms p50 / 126.24 ms p95. That is an authorization-blocked comparison, not an estimate of the cost of an already-authorized Keychain read. Without config, the candidate measured 108.04 / 121.32 ms; the baseline readiness p50s above span this result. Keep the deferral only for removing the startup authorization dependency.

Separate 60-second idle profiles measured 38.02 MiB baseline without config, 37.97 MiB candidate without config, and 37.97 MiB candidate with config (median and max identical within each run). All measured 0.00% idle CPU, at centisecond `ps` precision. No successful configured baseline reached idle, and there is no demonstrated steady-state RSS improvement. The 50 ms and 30 MB budgets remain unmet on this VM. Framework relinking and release-profile changes were not tested.

## Tray launch ordering and release profiles

Native arm64 builds on the same macOS 26.6.2 M4 Pro VM, empty provider config, fresh processes with system caches left warm. A temporary probe recorded first main-queue callback, hotkey registration and menu attachment. An external observer checked the application's AX extras menu item for on-screen geometry; this is time to an externally observable status item, not pixel presentation. Quartz did not report the menu bar item as a window owned by the tray PID. No timing marker was kept in production.

### AppKit ordering and status representation

Twelve launches per variant in alternating order. Visibility requires the AX item's size and position to place it within the main display. The separate initial size-only pass could report items before their placement was known; for text and deferred text it reported 96.76 / 107.73 and 93.66 / 107.89 ms respectively. The stricter position check gave the figures below and is the visibility proxy used for the comparison.

| Variant | Ready p50 / p95 | Status item in AX p50 / p95 | Menu attached p50 / p95 | Hotkeys registered p50 / p95 | RSS p50 |
|---|---:|---:|---:|---:|---:|
| Text, existing ordering | 98.28 / 122.69 ms | 207.77 / 725.61 ms | 86.08 / 110.46 ms | 86.09 / 110.46 ms | 38.20 MiB |
| Accessory then explicit `finishLaunching()` | 101.86 / 109.51 ms | 209.17 / 703.16 ms | 88.47 / 95.84 ms | 88.47 / 95.85 ms | 38.25 MiB |
| Text, status item dispatched after loop entry | 47.93 / 57.05 ms | 209.10 / 237.71 ms | 90.90 / 101.20 ms | 41.06 / 46.16 ms | 38.23 MiB |
| System template image | 105.30 / 120.38 ms | 458.60 / 712.13 ms | 92.07 / 98.31 ms | 92.07 / 98.31 ms | 41.22 MiB |

The baseline already sets Accessory before AppKit's implicit `finishLaunching()`. Early explicit completion and the template image did not improve median readiness or status visibility; the icon also added about 3 MiB of RSS. Deferral advanced the registration and readiness markers and improved the tail of AX geometry discovery in this sample, but not median status appearance. The AX discovery tail varied substantially with the detection condition; it does not establish a pixel-presentation improvement.

In a separate 16-launch-per-build trial, posted Control–Option–Space at the readiness marker and verified that the drawer was onscreen without changing foreground, 16/16 on each build. From process spawn to drawer appeared: **181.02 / 212.42 ms** baseline versus **182.89 / 191.16 ms** deferred (p50 / p95). From key post to drawer appeared: **93.34 / 116.78 ms** versus **89.13 / 127.97 ms**. The early marker did not reliably translate to faster user interaction, and the menu attached later at the median. Retain the original launch sequence and text item.

### Release build comparison

Used three clean target directories and `cargo build --release --locked -p compuse-cli --bin compuse` with cached dependencies, measuring wall-clock time with `time -p`. Both LTO candidates set `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1` and `CARGO_PROFILE_RELEASE_STRIP=symbols` along with their respective `CARGO_PROFILE_RELEASE_LTO`. Instrumentation was identical across the builds. Measured 20 launches per profile in alternating order, retaining the default text and eager status-item behavior. RSS is from `ps` two seconds after the visibility/readiness checks. Build times cover one clean native build each, not incremental builds or the universal release pipeline.

| Release profile | Clean build wall clock | CLI binary bytes | Readiness p50 / p95 | RSS p50 / p95 |
|---|---:|---:|---:|---:|
| Cargo default | 28.02 s | 7,592,496 | 93.46 / 110.01 ms | 38.26 / 38.33 MiB |
| Thin LTO, one codegen unit, stripped | 33.29 s | 5,468,768 | 92.43 / 110.09 ms | 38.22 / 38.28 MiB |
| Fat LTO, one codegen unit, stripped | 49.25 s | 4,875,088 | 94.71 / 110.06 ms | 38.03 / 38.14 MiB |

The binaries were 28% and 36% smaller, but the readiness p95 was unchanged and the largest RSS difference was 0.23 MiB. Clean builds took 19% and 76% longer. Do not change `Cargo.toml`. Neither variant meaningfully moves the 50 ms or 30 MB budgets.

## ScreenSpot-Pro: compare Fireworks vision models

Re-ran the same first 120 macOS rows as the prior raw/grid experiment, matching row IDs across both models. Command: `python scripts/screenspot_eval.py --dataset screenspot-pro --source macos --mode raw --limit 120 --workers 2 --reasoning-effort none --model <model>`. Both used the same single-image center-coordinate prompt and prewarmed cache. Scores count unparsed responses as misses.

| Fireworks model | Correct | Parsed | Text | Icon | Reported input / output tokens | Latency p50 / p95 |
|---|---:|---:|---:|---:|---:|---:|
| `deepseek-v4p1-flash` | 50/120 (41.67%) | 120/120 | 46/88 | 4/32 | 131,225 / 1,562 | 1,389.8 / 2,442.4 ms |
| `qwen4-max` | 105/120 (87.50%) | 119/120 | 81/88 | 24/32 | 479,068 / 1,859 | 1,947.5 / 3,861.3 ms |

Qwen gained 57 rows and lost 2 (exact paired two-sided p = 6.14e-15), a net 45.83 percentage points. Median latency went up 40%, and input tokens were 3.65× higher. Adopt Qwen for implicit and explicit Fireworks provider selection in macOS `see` and the tray screen question, unless a model is explicitly requested. Keep the AX text planner, existing vision fallback, and Windows routes unchanged. A live `compuse see` with no model override returned the expected Calculator display value, verified independently over AX. This is one sample of coordinate grounding and one native smoke check, not a full-split or open-ended QA benchmark.

## Native macOS CLI task qualification

Used the M4 Pro macOS 26.6.2 VM and `compuse run --backend macos --mode foreground --delay 0 --provider fireworks --model accounts/fireworks/models/deepseek-v4p1-flash --max-steps 12 --json <trace>` with only the stated apps allowlisted, no memory, disposable fixture files and folders, and no blanket approval. `compuse-eval` ships simulated apps, so the native runner used the real CLI and checked AX or the filesystem independently of planner status and action receipts. The three switch tasks required both the correct total and Finder frontmost, with a verified switch action after computing.

The encrypted-config smoke run cleared provider environment variables. It timed out before attaching at the 18 s watchdog. All 557 sampled main-thread stacks were blocked in `SecKeychainFindGenericPassword` via `providers::choose → stored_key → read_config → unseal`. The blocking Security Server call was observed; the exact authorization state was not independently verified. No ACL or authorization changes were attempted. The table below is a real-provider **environment-key fallback**, not a Keychain qualification.

| Native task (3 trials each) | Baseline externally verified | After snapshot fix | After runtime outcome | After wall p50 / p95 |
|---|---:|---:|---|---:|
| Calculator compute | 0/3 | 3/3 | 3 committed | 2,573.00 / 2,637.79 ms |
| Calculate, then switch to Finder | 0/3 | 3/3 | 3 committed | 2,240.40 / 2,655.21 ms |
| TextEdit type and save a disposable file | 0/3 | 0/3 | 3 refused | 1,031.89 / 1,178.46 ms |
| Finder create a named folder | 0/3 | 0/3 | 3 refused | 584.47 / 609.79 ms |
| Read System Settings Appearance selection | 0/3 | 0/3 | 2 indeterminate; 1 committed for an unrelated UI change | 575.00 / 3,356.08 ms |

Externally verified task success rose **0/15 → 6/15 (40%)**; the raw runtime outcomes are not the success oracle. Before the change, all six Calculator/switch runs stalled at the 12-step limit and none dispatched a switch. Calculator's unnamed AX display had an `AXValue` but was filtered out of the model observation. Retaining nonempty, non-sensitive unnamed `Role::Text` values within the existing label budget made all six runs succeed, with displayed totals independently checked. The paired subset median task wall time fell from 7,626.16 to 2,573.00 ms for Calculator, and 7,718.44 to 2,240.40 ms for the switch task.

TextEdit and Finder hit the conservative confirmation gate for command shortcuts; unattended stdin declined, and no saved text or requested folder was observed. The System Settings plan protocol has no answer field and the CLI run summary cannot relay a read-only answer. One final Settings run invoked a control and returned a generic `ui_changed` receipt, not an answer; the particular state change was not independently checked. The task is unverified, not a committed read. A baseline TextEdit run similarly reported a commit for observed in-memory text, not a verified file save. Do not loosen confirmation or promote generic UI changes to verified task outcomes. An answer channel with a read-only execution policy and task-specific evidence for file persistence remain follow-ups.

| Per-step telemetry, p50 / p95 | Baseline, all 87 steps | After, all 34 steps |
|---|---:|---:|
| Observe | 0.00 / 43.51 ms | 0.00 / 134.91 ms |
| Plan | 567.29 / 692.90 ms | 477.90 / 1,553.08 ms |
| Act | 26.62 / 51.04 ms | 1.18 / 47.00 ms |
| Verify | 41.70 / 51.87 ms | 6.02 / 148.79 ms |
| Input tokens | 636 / 983 | 574 / 1,261 |
| Output tokens | 49 / 49 | 27 / 49 |
| Cache-read tokens | 292 / 330 | 302 / 1,402 |

The engine carries the verified observation into the next step and accounts for that work under verify. On the 15 steps with nonzero standalone observe in each suite, the p50/p95 was 12.09/170.68 ms before and 10.66/251.05 ms after. On the 19 after-steps with nonzero act/verify, p50/p95 was 15.21/649.53 ms and 34.77/1,524.80 ms, respectively. These are CLI step totals (up to three actions), not single-action latencies. The step/task mix changed, samples are small, and provider timings vary; the table does not establish within-phase performance improvements.
