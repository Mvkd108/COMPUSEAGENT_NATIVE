# 0007. Core implementation language: Rust

- Status: Accepted (owner approval, 2026-12-02)
- Date: 2026-12-02
- Governs: the runtime, the platform backends, the CLI, the MCP server, and the native ABI

## Context

The current code (M001–M003) is about 4,500 lines of C# contracts and tests, with no runtime yet, so switching languages costs little today. Requirements: Windows and macOS (`0006`), fast startup for CLI and MCP use, a small footprint while running in the background, a stable C ABI for bindings, and direct access to UI Automation (COM) and AX (Objective-C/C).

Most of an agent's wall-clock latency comes from model round trips and accessibility-tree capture, which are cross-process calls into the target application. No language removes those costs. The language matters for startup time, memory, distribution, and how cleanly one codebase can call both platforms' APIs.

Prior art: the closest projects, Vercel Labs agent-desktop and Terminator (mediar-ai), are Rust accessibility-tree automation layers. The first is reported to run on macOS, Windows, and Linux. The second is Windows-first, with experimental macOS support. See `docs/research/open-source-computer-use.md`.

## Decision

- Write the runtime, platform backends, CLI, and MCP server in Rust: one codebase, one static binary per platform.
- Windows backend: the `windows` crate (Microsoft's official bindings) for UI Automation through COM, using cache requests for batched property fetches, and `SendInput` for input.
- macOS backend: `objc2` and the Accessibility framework (AXUIElement), ScreenCaptureKit, and CGEvent.
- Keep Protobuf `compuse.v1` as the external contract and generate the Rust types with `prost`. The canonical wire vectors from the C# tests become Rust golden tests, so the two implementations prove they are equivalent.
- Expose a C ABI for bindings to Swift, C#, Python, or TypeScript.
- Retire the .NET projects after the Rust contracts pass the same golden vectors.

## Consequences

- One implementation for both platforms, with no runtime to install and a fast cold start.
- UI Automation work in Rust is less ergonomic than FlaUI in C#. Hand-written COM wrappers are needed.
- The Muesli C# safety logic is ported rather than reused directly.

## Port of M001–M003 (done 2026-12-02)

- The crates `compuse-contracts`, `compuse-requests`, and `compuse-protocol` replace `Compuse.Contracts`, `Compuse.Requests`, and `Compuse.Protocol`. The Rust encoders reproduce both C# canonical wire vectors byte for byte, and the C# projects were then deleted. Git history keeps them.
- States the C# types rejected at runtime cannot be represented in Rust:
  - `UtcInstant` replaces `DateTimeOffset`. It is UTC-only, at 100-nanosecond precision, for years 1 to 9999.
  - The enums have no unspecified member.
  - `OperationResult` stores its outcome detail as one enum, so an outcome cannot be paired with the wrong detail.
- Text limits stay in UTF-16 code units. Duplicate-source detection keeps .NET `OrdinalIgnoreCase` semantics: per-character simple uppercasing, under which `ß` and `SS` stay distinct.
- Verified: Rust `char::is_whitespace` matches the code points that Microsoft's `Char.IsWhiteSpace` documentation lists: U+0009–U+000D, U+0020, U+0085, U+00A0, U+1680, U+2000–U+200A, U+2028, U+2029, U+202F, U+205F, and U+3000. `crates/compuse-contracts/tests/text.rs` asserts this over every Unicode scalar value. Residual caveat: the documentation says the SpaceSeparator category "includes" its listed characters, so the list's completeness rests on the Unicode `Zs` category, not on the documentation.
- Protobuf types are generated at build time by `prost-build`, with `protoc-bin-vendored`, into `target/`. Generated code is not committed.
- The M001 JSON converter became `OperationOutcome::token` and `FromStr`. ProtoJSON was never an external contract.

## Alternatives considered

- **Stay on C#/.NET.** Strong on Windows (FlaUI, UI Automation), and NativeAOT improves startup. Rejected because macOS AX support would need hand-written Objective-C interop with weaker tooling, and the deployment footprint is larger.
- **Swift on macOS plus C# on Windows.** Gives the best native API access on each platform. Rejected: two codebases double the work on every feature and every safety rule.
- **Go.** Simple cross-compilation. Rejected: COM and Objective-C interop are weaker, and garbage-collector pauses affect the input path.
- **Python or TypeScript.** Have the largest agent ecosystems. Rejected for the core: slow startup, heavier distribution, and weaker native interop. They remain good choices for SDK bindings over the C ABI or MCP.
