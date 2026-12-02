# Session 2026-12-02 — Windows backend

## Done

- Research: `docs/research/windows-backend.md`. Sources: Microsoft docs on UIA threading, caching, FindAllBuildCache, ElementFromHandle, RuntimeId, control types, SendInput, KEYBDINPUT, virtual keys, SetForegroundWindow, and process APIs; plus the `windows` 0.101.0 source, read directly.
- ADR 0010, including the safety invariants for the `uia` module, which take the place of `// SAFETY:` comments.
- `crates/compuse-windows`:
  - `mapping`: platform-neutral, 9 tests.
  - `uia`: Windows-only, the only module with `unsafe`. MTA apartment guard, window identity re-checks, one `BuildUpdatedCache` per snapshot, an in-process walk capped at 5,000 nodes and depth 64, pattern actions, and `SendInput` keys only while the approved window is foreground.
  - `examples/snapshot.rs` and an ignored live test.

## Checks run (Linux container)

- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `cargo clippy -p compuse-windows --target x86_64-pc-windows-msvc --all-targets -- -D warnings`: clean.
- Negative control: changing one mirrored constant by 1 failed the Windows build at the compile-time assertion. Restoring it passed.
- `cargo test --workspace`: 117 passed.
- Comment ratchet: ok.

## Findings

- `windows` 0.101 `VARIANT` has no `Drop`, so `OwnedVariant` calls `VariantClear`. A null COM out-interface surfaces as `Err` with `HRESULT(0)`.
- Caching `ValueValue` would copy password text into this process. Values are read per element, only for elements that are not passwords.
- `SendInput` does not report UIPI blocks. The engine's post-action observation is the only detector.

## Not done

- Nothing has run against a real desktop. Linking and the tests run on CI's `windows-latest`, and the live test is ignored there.
- No `observe_ms` measurements on Windows.
