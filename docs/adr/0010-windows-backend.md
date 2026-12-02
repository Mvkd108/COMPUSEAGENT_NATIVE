# 0010. Windows backend over UI Automation

- Status: Accepted
- Date: 2026-12-02
- Governs: `crates/compuse-windows`
- Research: `docs/research/windows-backend.md`

## Context

The engine (`0009`) needs a `Backend` for Windows: one approved top-level window, observed through UI Automation (UIA), and acted on through control patterns and keyboard input. The workspace forbids `unsafe` code, but COM and Win32 calls are `unsafe` in the `windows` crate. Comments are banned (`0002`), so the safety reasoning that would usually sit in `// SAFETY:` comments must live somewhere else.

## Decision

1. **Crate layout.**
   - `mapping`: platform-neutral and safe. It holds the UIA ids, role and capability mapping, toggle and expand state decoding, RuntimeId-to-handle encoding, and key-chord-to-keystroke translation. It is compiled and tested on every OS.
   - `uia`: Windows only. It is the only module allowed to contain `unsafe`. The crate sets `unsafe_code = "deny"`, and only `uia` carries `#[allow(unsafe_code)]`.
2. **Threading.** `WindowsBackend::attach` initializes COM as MTA on the calling thread. It returns `AttachError::ThreadIsSingleThreadedApartment` if the thread is already STA. The backend is `!Send`, so COM uninitialization runs on the same thread.
3. **Snapshot.** One `BuildUpdatedCache` call per snapshot, using the cache request, scope, filter, and properties listed in the research, followed by an in-process walk limited to 5,000 nodes and depth 64.
   - Element handle: the RuntimeId integers as little-endian bytes.
   - Application id: the lowercase image file name, for example `notepad.exe`.
   - Offscreen elements are reported as disabled.
   - `ValueValue` is never part of the cache request, because caching it would copy password-field contents into this process before the password check runs. Values are read one at a time with `GetCurrentPropertyValue`, only for elements that offer a writable or readable Value pattern and are not passwords. This costs one cross-process call per such element and is accepted as the safety trade-off.
4. **Actions.** Each action looks up the live element by handle from the latest snapshot, calls `GetCurrentPattern`, casts the result to the pattern interface, and calls the pattern method.
   - Scrolling uses a small increment or decrement on one axis.
   - `focus` uses `SetFocus`.
   - Keys go through `SendInput`, and only while the approved window is foreground.
   - Error mapping: `UIA_E_ELEMENTNOTAVAILABLE` or a handle missing from the map → `StaleElement`. `UIA_E_NOTSUPPORTED`, `UIA_E_ELEMENTNOTENABLED`, or a failed pattern cast → `Unsupported`. A window that is gone or not foreground for keys → `Unavailable`. Anything else → `Failed`.
5. **Window identity.** `WindowTarget` records the HWND, process id, process creation time, and image name. It is re-validated before every snapshot and action. A mismatch means `Unavailable`, never a silent rebind.
6. **Safety invariants for `uia`**, the record that would otherwise be `// SAFETY:` comments:
   - Every COM call happens on the thread that holds the `ComApartment` guard. The backend is `!Send` and `!Sync`.
   - Interface pointers come only from `windows` crate wrappers, which manage reference counts. No raw pointer outlives the call that produced it, except `SAFEARRAY` pointers owned by a `VARIANT`.
   - Every `VARIANT` received from UIA is wrapped in `OwnedVariant`, which calls `VariantClear` exactly once on drop. Union fields are read only after checking `vt`.
   - `SAFEARRAY` reads check that the array is one-dimensional with `VT_I4` elements. They check the lower and upper bounds before `SafeArrayGetElement`, and read into a local `i32`.
   - Process handles from `OpenProcess` are wrapped in `OwnedHandle`, which calls `CloseHandle` on drop.
   - `QueryFullProcessImageNameW` writes into a stack buffer whose capacity is passed in, and only the returned length is read.
   - The `INPUT` structures passed to `SendInput` are fully initialized, and their size is passed as `size_of::<INPUT>()`.
   - The HWND is used only after `IsWindow` passes and the process identity re-check succeeds. A stale HWND can at worst fail a call, because UIA and Win32 validate handles.
7. **Verification on Windows.** The `mapping` constants are asserted equal to the `windows` crate constants at compile time. CI builds and tests the crate on `windows-latest`. Live UIA tests are `#[ignore]`d.

## Consequences

- The mapping logic is tested everywhere, and the unsafe surface sits in one reviewed module.
- On a real desktop, observation cost is one UIA round trip plus an in-process walk. It has not been measured yet: `observe_ms` waits for a Windows machine.
- Keyboard input needs the approved window in the foreground. Agents cannot type into background windows; this matches the current product's foreground-only design.

## Alternatives considered

- **FlaUI from C#.** Rejected by ADR 0007.
- **Per-property `Current*` calls.** Rejected: one cross-process call per property ([Caching]).
- **`FindAllBuildCache(TreeScope_Subtree)`.** Rejected: it returns a flat list with no depth, and `BuildUpdatedCache` plus cached children preserves the tree shape.
- **Mouse clicks at element centers.** Rejected for v1, together with coordinate actions (ADR 0009).
- **Allowing `unsafe` workspace-wide.** Rejected: the unsafe surface is confined to one module.
