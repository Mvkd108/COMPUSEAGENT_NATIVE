# Screen observer: seeing what the user sees, cheaply and with consent

## Question

How can we capture the text the user sees in allowed apps as it changes, at near-zero idle cost, including Electron chat apps? We want event-driven capture, not polling and not screenshots. And what do existing screen-memory products teach us?

## Sources

### Windows, UI Automation events

All read 2026-12-03 on learn.microsoft.com:
- uiauto-eventsforclients;
- uiauto-threading;
- uiauto-event-ids;
- the reference pages for AddAutomationEventHandler, AddStructureChangedEventHandler, IUIAutomation5::AddNotificationEventHandler, IUIAutomation6::CreateEventHandlerGroup, AddEventHandlerGroup, put_CoalesceEvents, and CoalesceEventsOptions.

What they say:
- **Events replace polling.** "This capability improves performance by eliminating the need to continually poll." Scope, too: "Efficiency is also improved by the ability to listen for events only within a defined scope."
  - Subtree registration adds "only one handler for the root of sub-tree".
  - Providers do not raise every event: "Do not assume that all possible events are raised".
- **Relevant event IDs:**
  - `UIA_Text_TextChangedEventId` (20015): "raised whenever textual content is modified".
  - `UIA_StructureChangedEventId` (20002).
  - `UIA_LiveRegionChangedEventId` (20024, Windows 8+).
  - `UIA_NotificationEventId` (20035, Windows 10 1709+).
  - `UIA_TextEdit_TextChangedEventId` (20032).
  - `UIA_ActiveTextPositionChangedEventId` (20036).
- **Grouping and coalescing.**
  - `CreateEventHandlerGroup` and `AddEventHandlerGroup` (Windows 10 1809+): "clients should use the handler group methods to register event listeners instead of individual event registration methods."
  - `CoalesceEvents` (Windows 10 1607+) filters duplicate events. It is disabled by default.
- **Threading.**
  - Make UIA calls from a separate MTA thread that owns no windows.
  - Handlers run on a non-UI thread, and UIA calls are safe inside them.
  - Add and remove handlers on a single thread.
  - "an event [may] be delivered to an event handler after the handler has been unsubscribed".

### macOS, AXObserver

These come from the SDK header documentation carried in `objc2-application-services` 0.3.2 (`HIServices/AXUIElement.rs`), plus Apple's AXObserver page and the Carbon notifications list (JSON API).

- `AXObserverCreate(pid, callback, &observer)` "Creates a new observer that can receive notifications from the specified application". It is created **per process**.
- `AXObserverAddNotification(observer, element, name, refcon)` registers on a specific element. It fails with `kAXErrorNotificationUnsupported`, and "the system-wide accessibility object does not support notifications".
- Delivery is on a run loop: `CFRunLoopAddSource(CFRunLoopGetCurrent(), AXObserverGetRunLoopSource(observer), …)`.
- `AXObserverCreateWithInfoCallback` delivers an info dictionary.
- Notifications include:
  - `kAXValueChangedNotification`, `kAXCreatedNotification`, `kAXUIElementDestroyedNotification`;
  - `kAXFocusedUIElementChangedNotification`, `kAXFocusedWindowChangedNotification`;
  - `kAXRowCountChangedNotification`, `kAXSelectedChildrenChangedNotification`;
  - `kAXApplicationActivatedNotification`, `kAXWindowCreatedNotification`.
- Layout-changed, announcement and title-changed notifications were not on the page read, so they are unverified.
- **Second pass (2026-12-03): the SDK header.** Source: `AXNotificationConstants.h`, Apple Inc., macOS 11.3 SDK, read through the phracker/MacOSX-SDKs mirror (https://github.com/phracker/MacOSX-SDKs, path `MacOSX11.3.sdk/.../HIServices.framework/Versions/A/Headers/AXNotificationConstants.h`).
  - The string values are `AXValueChanged`, `AXCreated`, `AXUIElementDestroyed`, `AXRowCountChanged`, `AXTitleChanged`, `AXLayoutChanged`, `AXAnnouncementRequested`, `AXFocusedWindowChanged` and `AXSelectedChildrenChanged`. The announcement text is under `AXAnnouncementKey`.
  - Apple's documentation pages for these constants (JSON API) confirm the names and meanings, but not the string values. The values come from the header.
  - On scope, the header says: "When you want to receive a notification from any element in an application, use the application UIElement; you then receive the notification regardless of which element in the application sends the notification."
  - `objc2-core-foundation` 0.3.2 does not mark `CFRunLoop` as `Send`. Whether `CFRunLoopStop` may be called from another thread was not verified.

### Electron and Chromium

- **Electron accessibility tutorial and `app` API** (electronjs.org, read 2026-12-03).
  - Accessibility is enabled "automatically … in the presence of assistive technology".
  - On macOS a third-party client can turn it on by setting `AXManualAccessibility` to true on `AXUIElementCreateApplication(pid)`.
  - The `accessibility-support-changed` event fires when it changes.
  - No Windows client-side mechanism is documented.
- **Chromium `docs/accessibility/overview.md`.** "Accessibility features in Chrome are off by default and enabled automatically on-demand".
  - `--force-renderer-accessibility=[basic|form-controls|complete]` forces it on.
  - The renderer sends the tree over IPC to the browser process, which caches it and answers native API calls from that cache.
- **`uiautomation.md`.** Chromium's UIA provider "is currently under development … `--enable-features=UiaProvider`". The page is undated.
- **Windows detection in the source.** Read: `legacy_render_widget_host_win.cc` and `browser_accessibility_state_impl_win.cc` (main, 2026-12-03), and the chromium.org design document.
  - Chromium raises `NotifyWinEvent(EVENT_SYSTEM_ALERT, hwnd, 1, CHILDID_SELF)` as a "honey pot" while web-content accessibility is off.
  - A `WM_GETOBJECT` for object id 1 calls `OnScreenReaderHoneyPotQueried()`.
  - `UiaRootObjectId` and `OBJID_CLIENT` queries set "UIA requested" and "MSAA requested" flags. MSAA queries return the web-content root.
  - The browser process also detects known assistive technology by loaded modules and registry keys.
  - **Not verified:** how those flags become an accessibility mode (that code is in `ui/accessibility`, not read), and whether a UIA client alone gets full web content.
  - No auto-disable after inactivity was found.
- **Implication.** On Windows, a client that hooks `EVENT_SYSTEM_ALERT` for object id 1 and answers with `AccessibleObjectFromEvent`, which sends `WM_GETOBJECT` for that id, is the documented trigger. Querying `OBJID_CLIENT` (MSAA) reaches the web-content tree. This must be verified live on Slack, Discord and WhatsApp desktop before we rely on it.

### Prior art

Read 2026-12-03:

- **screenpipe** (README and LICENSE.md).
  - **Licence:** the "Screenpipe Commercial License" is source-available, not open source. Versions released earlier under MIT stay MIT. We take ideas only, and copy no code (§5).
  - **Capture:** it "captures full accessibility tree, OCR as fallback". It is event-driven: it "listens for meaningful events — app switches, clicks, typing pauses, scrolling".
  - **Storage:** SQLite FTS5.
  - **Self-reported cost:** "CPU: approximately 5-20%", "RAM: approximately 0.5-3 GB".
  - **Filters:** window, app, passwords, and a PII model.
  - **"Pipes"** are scheduled agents defined in markdown.
- **Microsoft Recall** (Windows blog, 2024-09-27; Learn "manage-recall", 2025-12-10).
  - **Consent:** "Recall is an opt-in experience." Snapshots are available only after Windows Hello authentication.
  - **Keys:** per-snapshot keys, protected by the TPM inside a VBS enclave.
  - **Sensitive-content filter:** on by default, on device. "snapshots won't be saved when potentially sensitive information is detected".
  - **Exclusions:** app and URI filter lists; private browsing is never saved; `WDA_EXCLUDEFROMCAPTURE` is honoured.
  - **Retention:** storage caps from 10 to 150 GB, and age limits from 30 to 180 days.
  - **Capture:** "Snapshots are taken periodically while content on the screen is different", which is periodic with a change check.
- **OpenRecall** (README). AGPL-3.0, so ideas only. It takes periodic screenshots and runs OCR, and recommends an encrypted volume.

## Conventional option and our candidates (§8)

| Option | Cost | Note |
| --- | --- | --- |
| Periodic screenshots + OCR (OpenRecall; Recall with a change check) | Image capture and OCR at every interval; megabytes per day | Rejected. Pixels hold more than the user meant to share, and the cost is high. |
| Accessibility tree on events, with OCR fallback (screenpipe) | Self-reported 5–20% CPU and 0.5–3 GB RAM, including other features | The closest prior art |
| **Adopted: event-driven, per-app, diff-only text capture** | An event marks a subtree dirty. We debounce, re-read only that subtree, and store only lines that were not already in it. | The target is idle CPU near zero, and bytes per day proportional to *new* text, not to screen time. |
| Delegation-first: read through MCP connectors (mail, calendar, chat) where they exist | No screen reading at all for those sources | Complementary. It is exact where available, and the screen observer covers the rest. |

## Decisions to carry into the ADR

- Observe only apps the user allowed. Attach per app (per process on macOS).
- Never read password fields, and honour capture exclusion. Redact before storage.
- On a text, structure or live-region change, mark the subtree dirty, debounce, re-read it, and keep only the new text.
- Electron:
  - macOS: set `AXManualAccessibility` on allowed Electron apps only.
  - Windows: answer the Chromium honey pot for allowed apps only. This is pending live verification.
- MCP connectors are the preferred source when the user has them.

## Open

- Live verification on Slack, Discord and WhatsApp desktop (Windows and macOS). Measure the CPU cost to the observed app after enabling.
- How chat apps expose message authors and timestamps in the accessibility tree. This decides whether "who sent it" is exact or inferred.
- Encryption at rest: DPAPI and Keychain, and whether to gate access behind Windows Hello or Touch ID as Recall does.
