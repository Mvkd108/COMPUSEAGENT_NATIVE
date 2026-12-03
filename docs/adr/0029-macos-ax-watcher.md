# 0029. macOS watcher: one AXObserver per app on its own run loop, feeding the observer pump

- Status: Accepted
- Date: 2026-12-03
- Governs:
  - `compuse-macos`: `AppWatcher`, `WatchTiming` and `MacBackend::attach(pid)` (`src/watch.rs`, `src/ax.rs`).

Research: `docs/research/screen-observer.md` (macOS AXObserver, second pass).

## Context

The macOS counterpart of ADR 0028. It must:
- learn of text changes in an allowed app;
- re-read it through the same `Pump`, with consent checked on the header before every read;
- cost nothing while the app is quiet.

## Options (§8)

- **Conventional: poll the tree.** Rejected for the reasons given in ADR 0028.
- **One observer per window element.** It misses windows created later and needs re-registering. Rejected: the header says that registering on the application element delivers notifications "regardless of which element in the application sends" them.
- **Adopted: one `AXObserver` per app, on the application element, created with `AXObserverCreateWithInfoCallback`.** The info callback is what carries the `AXAnnouncementKey` text.
  - Subscribed notifications: `AXValueChanged`, `AXCreated`, `AXUIElementDestroyed`, `AXRowCountChanged`, `AXTitleChanged` and `AXAnnouncementRequested`. The string values come from the SDK header.
  - A notification the app rejects is skipped. Start fails only if none can be registered.

## Decision

- **Two threads.**
  - The listener thread owns the observer and its run loop source. Its callback only sends a `Signal`.
  - The pump thread owns a `MacBackend` attached by pid and runs `compuse_observer::run`.
  - Neither thread shares a Core Foundation object with the other.
- **Stopping.** `CFRunLoop` is not `Send` in the bindings, and calling `CFRunLoopStop` from another thread is not verified. So the listener runs the loop in 1-second slices and checks a stop flag between them.
  - Idle cost is one wake-up per second on that thread, and stopping takes at most one second.
  - This is a known cost, to be measured. If the cross-thread stop is later verified, it can be removed.
- **Callback context.** The callback's context is a pointer to a boxed `Sender`. The box lives until every notification is removed and the observer is released.
- **Header.**
  - The app is the process image name.
  - The container and title are the focused window's `AXTitle`.
  - `excluded_from_capture` is always false, because AX exposes no capture-exclusion flag. Private-window titles are still refused by `Consent`.
- **Lines** come from `lines_from_snapshot` (ADR 0028). The backend blanks password values.
- **Timing defaults** are the same as on Windows (400 ms quiet, 3000 ms maximum wait). They are not tuned yet.

## Verification

- Type-checked, and clippy-clean, for `aarch64-apple-darwin`. CI builds it on macOS. **It has not run against a live app.**
- The shared pump is tested on Linux (`crates/compuse-observer/tests/pump.rs`).

## Open

- Electron apps expose web content only once accessibility is on (`AXManualAccessibility`). Turning it on changes the target app's state, so it gets its own decision.
- Which notifications Slack, Teams, Discord and WhatsApp raise on macOS.
- Idle cost of the one-second slices, to be measured against `docs/performance.md`.
