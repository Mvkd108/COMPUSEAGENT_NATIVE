# Product context

## Thesis

COMPUSEAGENT_NATIVE is an open-source computer-use agent for Windows and macOS.
The aim is to be the best open-source alternative: accessibility-first, fast,
verified, and safe. It is deep enough to carry out long tasks in signed-in apps
and browsers, such as finding a specific movie scene on a streaming service.
It learns from every open-source project, but copies code only under the
license rules (`docs/adr/0005-learn-from-open-source.md`). Rules for agents
are in `AGENTS.md`.

The first product capability is a reliable `drop_files` semantic operation. It
must use the correct Windows mechanism instead of treating every file transfer
as a mouse gesture.

## North star (`docs/product/vision.md`)

The product is a second brain with hands. It watches with consent, infers
context (for example, a video a client sent in chat to be edited by Friday),
remembers and reminds, offers "put an agent on it", and acts through computer
use and MCP tools. The worked example in `docs/product/vision.md` is the
observer's yardstick. The capable agent is the foundation, not the product.
The product is a consented, local-first companion that observes how the user works, remembers
it, tracks everything in flight, learns routines, and eventually runs personal
models trained on the user's own verified work. The first user is a developer
running 15–20 agent sessions at once. The first scenario is the session
switchboard: "what needs me right now?".

## Settled stack

- Rust for contracts, runtime, platform backends, policy, CLI, MCP server,
  and diagnostics (`docs/adr/0007-core-language.md`).
- Windows backend: UI Automation over COM through the `windows` crate.
  macOS backend: AX through `objc2`.
- Protobuf binary package `compuse.v1` is the canonical external contract.
- A C ABI will expose the core to other languages. That ABI is not defined
  yet.
- Platforms: Windows and macOS (`docs/adr/0006-target-windows-and-macos.md`).

## Outcome vocabulary

Exactly `committed`, `refused`, `failed`, and `indeterminate`.

An OS or API success return is diagnostic evidence only. A `committed` result
requires at least one `ExternalSideEffectObservation`.

## Out of scope until separately prepared

- Hyper-V, GUI, cloud platform, networking, installers, browsers
- Runtime, CLI, C ABI, OLE/Shell, or actual `drop_files` execution
- The superseded C++/Go/Hyper-V platform plan from 2026-08-15
