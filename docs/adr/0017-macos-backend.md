# 0017. macOS backend over the Accessibility API

- Status: Accepted
- Date: 2026-12-03
- Governs: `crates/compuse-macos`; `--backend macos` in `compuse`
- Research: `docs/research/macos-backend.md`

## Decision

- **Crate layout, as on Windows (ADR 0010):**
  - `mapping`: platform-neutral and tested everywhere. It holds the AX attribute, role, action, and error values from the SDK headers; the role-to-`Role` and capability mapping; `kVK_*` key codes; `CGEventFlags` masks; and a generic `HandleRegistry`.
  - `ax`: macOS only. It is the only module with `unsafe`, under crate-level `unsafe_code = "deny"`.
- **Observation:** one batched attribute read per element, plus `AXValue` only for value-bearing roles that are not password fields.
- **Identity:** `CFEqual`-stable ids from the registry. **Application id:** the lowercase executable name, for example `textedit`, allowlisted with `--app`.
- **Actions:** AX actions and attributes. Keys go through non-deprecated `CGEvent` posting to the target pid.
- **Fail closed:** without Accessibility permission, attaching fails with instructions. An element whose password state is unknown is never written.

## Safety invariants for `ax`

These take the place of `// SAFETY:` comments (ADR 0002):

- Every AX call receives references to live `CFRetained` objects.
- Out-pointers are local `*const` slots, passed as `NonNull`, and are adopted with `CFRetained::from_raw` only when the call returned Success and the pointer is non-null. "Copy" functions return +1 references, which `from_raw` takes over.
- `cast_unchecked` from an opaque `CFArray` to `CFArray<CFType>` is sound because every CF object is a `CFType`. Elements are then type-checked with `downcast`.
- `proc_pidpath` writes into a 4 KiB heap buffer whose size is passed in, and only the returned length is read.

## Verification

- 7 mapping tests on every OS.
- `cargo clippy -p compuse-macos --target aarch64-apple-darwin -- -D warnings` is clean.
- A negative control (a deliberate type error in `ax`) fails the build, proving the macOS-only code is compiled.
- CI builds and tests the crate on `macos-latest`.
- **No live run on a Mac yet.**

## Innovation (§8)

- **Conventional:** one `AXUIElementCopyAttributeValue` call per attribute per element.
- **Adopted:** one batched call per element for ten attributes, the macOS counterpart of UIA cache requests.
- **To measure on a Mac:** whether pruning subtrees that cannot hold interactive elements cuts `observe_ms` by 2× or more.
