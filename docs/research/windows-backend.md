# Windows backend: UI Automation client and input

Researched 2026-12-02 for `crates/compuse-windows` (`docs/adr/0010-windows-backend.md`), under `AGENTS.md` §1. Builds on `docs/research/agent-engine.md` §Q4.

## Questions

1. Which thread and apartment should UI Automation (UIA) calls run on?
2. How can one window's element tree, with every property the engine needs, be read without one cross-process call per property?
3. How is element identity obtained and compared?
4. How should keys be injected, and how do failures show?
5. How is the approved window's process identity bound and re-checked?
6. Which `windows` crate APIs, at the version used, expose all of this, and what are their ownership rules?

## Sources

| Ref | Source |
| --- | --- |
| [Threading] | Microsoft. *Understanding Threading Issues.* https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-threading |
| [Caching] | Microsoft. *Caching UI Automation Properties and Control Patterns.* https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-cachingforclients |
| [FindAllBuildCache] | Microsoft. *IUIAutomationElement::FindAllBuildCache.* https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationelement-findallbuildcache |
| [ElementFromHandle] | Microsoft. *IUIAutomation::ElementFromHandle.* https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomation-elementfromhandle |
| [RuntimeId] | Microsoft. *IUIAutomationElement::GetRuntimeId* and *IUIAutomation::CompareRuntimeIds.* https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationelement-getruntimeid |
| [ControlTypes] | Microsoft. *Control Type Identifiers.* https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-controltype-ids |
| [SendInput] | Microsoft. *SendInput function.* https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput |
| [KeyboardInput] | Microsoft. *About Keyboard Input* (extended-key flag). https://learn.microsoft.com/en-us/windows/win32/inputdev/about-keyboard-input |
| [KEYBDINPUT] | Microsoft. *KEYBDINPUT structure.* https://learn.microsoft.com/en-us/windows/win32/api/winuser/ns-winuser-keybdinput |
| [VK] | Microsoft. *Virtual-Key Codes.* https://learn.microsoft.com/en-us/windows/win32/inputdev/virtual-key-codes |
| [SetForegroundWindow] | Microsoft. *SetForegroundWindow function.* https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setforegroundwindow |
| [GetForegroundWindow] | Microsoft. *GetForegroundWindow function.* Win32 API, accessed 2026-12-17. https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getforegroundwindow |
| [ProcessApis] | Microsoft. *GetProcessTimes* and *QueryFullProcessImageNameW.* https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-getprocesstimes |
| [windows-rs] | Microsoft. `windows` crate 0.101.0, with `windows-core` and `windows-result` 0.101.0. Source read in the cargo registry on 2026-12-02. https://crates.io/crates/windows/0.101.0 |
| [UIA-props] | See `docs/research/agent-engine.md`. |

## Findings

1. **Apartment.** [Threading]: when the client might touch its own UI, "you should make all UI Automation calls from a separate thread", which "should not own any windows, and should be a … (MTA) model thread". Event handlers should also use MTA.
2. **Batching.** [Caching]: a cache request retrieves "all of the desired properties for all of the desired elements with a single method call". With child caching, children come from `GetCachedChildren`. `TreeScope_Element` must be included for the root's own properties to be cached. The cache "is valid only as long as nothing changes in the UI". Under the default full element mode, live pattern methods remain callable on the returned elements. `AutomationElementMode_None` would block `GetCurrentPattern` and `Invoke`.
3. **Tree size.** [FindAllBuildCache] warns that searching a whole subtree "could iterate through thousands of items and lead to a stack overflow". Traversal therefore needs node and depth caps.
4. **Identity.** [RuntimeId]: `GetRuntimeId` returns a `SAFEARRAY` of integers, to be treated as "an opaque value and used only for comparison", that is "unique to the UI of the desktop on which it was generated" and can be reused over time. `CompareRuntimeIds` compares content. [windows-rs] defines `UIA_RuntimeIdPropertyId` (30000), so the id can be cached with the other properties.
5. **Control types.** [ControlTypes] lists 41 ids, from 50000 (Button) to 50040 (AppBar). [windows-rs] defines the same values.
6. **Input.** [SendInput]:
   - Events are inserted "serially" and "not interspersed with other … input".
   - The function "is subject to UIPI", and when blocked, "neither GetLastError nor the return value will indicate" it.
   - The return value is the number of events inserted.
   - The function "does not reset the keyboard's current state".

   [KeyboardInput]: keyboard messages go to "the foreground thread that created the window with the keyboard focus". Insert, Delete, Home, End, Page Up, Page Down, the arrow keys, and the Windows keys are extended keys. [VK] gives the codes: Backspace 0x08, Tab 0x09, Enter 0x0D, Shift 0x10, Ctrl 0x11, Alt 0x12, Esc 0x1B, Space 0x20, PageUp 0x21, PageDown 0x22, End 0x23, Home 0x24, the arrows 0x25–0x28, Delete 0x2E, left Windows 0x5B, F1 0x70 to F12 0x7B, the digits 0x30–0x39, and the letters 0x41–0x5A.
7. **Foreground.** [SetForegroundWindow] lists its preconditions: no active menus, no `LockSetForegroundWindow`, and one of several input or ancestry conditions. It warns that the call can be denied even when those conditions hold.
8. **Process identity.** [ProcessApis]: both `GetProcessTimes` and `QueryFullProcessImageNameW` accept `PROCESS_QUERY_LIMITED_INFORMATION`.
9. **[windows-rs] 0.101.0 ownership facts** (read in source):
   - `VARIANT` has no `Drop` implementation, so callers must call `VariantClear`.
   - `BSTR` implements `Drop`.
   - A null out-interface becomes `Err(Error::empty())`, whose `code()` is `HRESULT(0)`. This is how a leaf element's empty cached-children result appears.
   - `IUIAutomationValuePattern::SetValue` takes `&BSTR`.
   - `GetRuntimeId` returns `*mut SAFEARRAY`.
   - `HWND` wraps `*mut c_void`.
   - The UIA error constants are `UIA_E_ELEMENTNOTAVAILABLE` (0x80040201), `UIA_E_ELEMENTNOTENABLED` (0x80040200), and `UIA_E_NOTSUPPORTED` (0x80040204).

## Adopted

- The backend runs on a thread that owns no windows, initialized as MTA. A thread already in STA is refused, not converted.
- Each snapshot makes one `BuildUpdatedCache` call on the window's root element:
  - The cache request scope is element plus subtree, filtered to the control view.
  - The cached properties are: RuntimeId, ControlType, Name, IsEnabled, AutomationId, IsPassword, HasKeyboardFocus, IsKeyboardFocusable, BoundingRectangle, IsOffscreen, ValueIsReadOnly, ToggleState, ExpandCollapseState, SelectionItemIsSelected, and the seven IsXPatternAvailable flags.
  - The tree is then walked in process through `GetCachedChildren`, capped at 5,000 nodes and depth 64.
- Values are read per element, and never for password elements, so password text is never fetched into this process. This costs one cross-process call per element with a Value pattern.
- Element handles are the RuntimeId integers encoded as little-endian bytes. For acting, the live element objects from the latest snapshot are kept in a map keyed by handle. A handle missing from the map, or `UIA_E_ELEMENTNOTAVAILABLE`, is reported as a stale element.
- Offscreen elements are kept but reported as not enabled, so the model cannot act on what the user cannot see.
- Keys are sent only when the approved window is the foreground window, after one `SetForegroundWindow` attempt. Every pressed key is released in the same `SendInput` batch. A short insert count is a failure. A silent UIPI block is left to the engine's post-action observation to detect.
- Does a switched snapshot prove that Windows accepted the foreground request? No: UI Automation can inspect a background window. Microsoft [GetForegroundWindow] identifies the window the user is working with and can return no window during activation changes. Resolve its executable independently of the UIA target before and after a switch. Missing foreground information leaves the action unverified. A rejected activation was reproduced in the engine fixture, not on a live Windows desktop.
- The approved window is bound to its handle, process id, process creation time, and image file name, and re-checked before every snapshot and action, as in Muesli's `ComputerUseWindowTarget`.
- Numeric ids (control types, property ids, virtual keys) are mirrored in a platform-neutral mapping module, so they can be tested on every OS, and asserted equal to the [windows-rs] constants at compile time on Windows.

## Open

- **Live verification.** None of this has run against a real desktop in this session; the container is Linux. CI on `windows-latest` builds the backend and runs the mapping tests. A live smoke test is provided but is `#[ignore]`d until it is confirmed to run on hosted runners.
- **Offscreen treated as disabled** may be too strict for elements that `ScrollIntoView` could reveal. To revisit with live evaluation data.
- **Browser content.** UIA trees for Chromium pages can exceed the node cap. The browser module (CDP) is the planned answer.
