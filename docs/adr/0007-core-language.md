# 0007. Core implementation language: Rust

- Status: Proposed, awaiting owner approval
- Date: 2026-12-02
- Governs: the runtime, the platform backends, the CLI, the MCP server, and the native ABI

## Context

The current code (M001–M003) is about 4,500 lines of C# contracts and tests, with no runtime yet, so switching languages costs little today. Requirements: Windows and macOS (`0006`), fast startup for CLI and MCP use, a small footprint while running in the background, a stable C ABI for bindings, and direct access to UI Automation (COM) and AX (Objective-C/C).

Most of an agent's wall-clock latency comes from model round trips and accessibility-tree capture, which are cross-process calls into the target application. No language removes those costs. The language matters for startup time, memory, distribution, and how cleanly one codebase can call both platforms' APIs.

Prior art: the closest projects, Vercel Labs agent-desktop and Terminator (mediar-ai), are Rust accessibility-tree automation layers. The first is reported to run on macOS, Windows, and Linux. The second is Windows-first, with experimental macOS support. See `docs/research/open-source-computer-use.md`.

## Decision (proposed)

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

## Alternatives considered

- **Stay on C#/.NET.** Strong on Windows (FlaUI, UI Automation), and NativeAOT improves startup. Rejected because macOS AX support would need hand-written Objective-C interop with weaker tooling, and the deployment footprint is larger.
- **Swift on macOS plus C# on Windows.** Gives the best native API access on each platform. Rejected: two codebases double the work on every feature and every safety rule.
- **Go.** Simple cross-compilation. Rejected: COM and Objective-C interop are weaker, and garbage-collector pauses affect the input path.
- **Python or TypeScript.** Have the largest agent ecosystems. Rejected for the core: slow startup, heavier distribution, and weaker native interop. They remain good choices for SDK bindings over the C ABI or MCP.
