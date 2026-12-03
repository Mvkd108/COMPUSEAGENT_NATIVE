# 0028. Windows watcher: UIA event handler group feeding the observer pump

- Status: Accepted
- Date: 2026-12-03
- Governs:
  - `compuse-windows`: `WindowWatcher` and `WatchTiming` (`src/watch.rs`);
  - `compuse-observer`: `Pump`, `FrameSource`, `Header`, `Signal`, `run` and `lines_from_snapshot`.

Research: `docs/research/screen-observer.md` (Windows UI Automation events).

## Context

ADR 0027 built the platform-neutral pipeline. A Windows source has to:
- learn that an allowed window's text changed;
- re-read it without costing anything while nothing happens;
- never read a window the user has not allowed.

## Options (§8)

- **Conventional: poll the tree on a timer.** This costs CPU when idle, and the cost grows with the poll rate. The UIA docs say events exist to remove "the need to continually poll".
- **WinEvent hooks (`SetWinEventHook`, out of context).** They need no COM implementation, but they need a message loop on the thread, and they are coarser (`EVENT_OBJECT_*`). Kept in reserve for the Chromium accessibility trigger (`EVENT_SYSTEM_ALERT`), which still has to be verified live.
- **Adopted: one UIA event handler group per watched window** (`IUIAutomation6::CreateEventHandlerGroup`, Windows 10 1809+). The docs recommend it over registering handlers one by one. The group covers:
  - `Text_TextChanged`;
  - `LiveRegionChanged`;
  - `StructureChanged`;
  - `Notification`.

  `SetCoalesceEvents(Enabled)` filters duplicate events. On older systems, handlers are registered one by one, without the notification handler. Handlers only post a `Signal` to a channel. All UIA reads happen on the watcher's own MTA thread, as the threading guidance requires.

## Decision

- **The watcher thread.** It enters the MTA, attaches `WindowsBackend` (ADR 0007's limits apply), subscribes, reports success or failure to `start`, then runs the neutral `run` loop.
  - When idle it blocks on the channel, so it does no work until an event arrives.
  - `stop` and `Drop` send `Stop` and join the thread, and the thread then calls `RemoveAllEventHandlers`.
- **Consent before every read.** `Pump` asks the source for a header only: app, title, container and capture exclusion. It checks consent on that before it calls `lines()`. Announcements are checked the same way.
  - A window whose display affinity can't be read counts as excluded, so a failure never leads to a read.
  - The tests show a refused or private window is never read.
- **Debounce.** The defaults are a 400 ms quiet period and a 3000 ms maximum wait. They are not tuned yet; live measurement will set them.
- **Lines from the tree** (`lines_from_snapshot`):
  - Only content roles are kept (text, heading, list item, cell, tree item, link, group, document, edit, other). Chrome is skipped (buttons, menus, toolbars, tabs, scroll bars, check boxes and the like).
  - A named element counts only if it is a leaf, so a list item whose name repeats its children's text isn't counted twice.
  - Edit and document controls contribute their value.
  - A password element becomes a password line, which the observer drops and counts. The backend already blanks password names and values.
  - A line equal to the one before it is skipped.
- **Container.** The container is the window title, which is often the conversation name in chat apps. Per-pane containers wait for live data.

## Verification

- The neutral pump, the snapshot reader and the run loop are tested on Linux (`crates/compuse-observer/tests/pump.rs`).
- The Windows code is type-checked and passes clippy for `x86_64-pc-windows-msvc`. CI builds it on Windows. **It has not run against a live app.**

## Open

- Which events Slack, Teams, Discord and WhatsApp desktop actually raise, and how they show authors.
- Debounce values, measured on real chats.
- Idle CPU and memory, to be measured against `docs/performance.md`.
