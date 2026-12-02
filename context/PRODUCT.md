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

## Settled stack

- Under review: Rust for the runtime and backends (`docs/adr/0007-core-language.md`).
- C# / .NET 10 for contracts, runtime, routing, policy, CLI, diagnostics, and
  managed tests.
- A later narrow C++/WinRT component only where native COM/OLE/Shell is
  justified.
- Protobuf binary package `compuse.v1` is the canonical external result
  contract.
- The native boundary will be a private, versioned C ABI. That ABI is not
  defined yet.
- Platforms: Windows and macOS (`docs/adr/0006-target-windows-and-macos.md`).

## Outcome vocabulary

Exactly `committed`, `refused`, `failed`, and `indeterminate`.

An OS or API success return is diagnostic evidence only. A `committed` result
requires at least one `ExternalSideEffectObservation`.

## Out of scope until separately prepared

- Hyper-V, GUI, cloud platform, networking, installers, browsers
- Runtime, CLI, C ABI, OLE/Shell, or actual `drop_files` execution
- The superseded C++/Go/Hyper-V platform plan from 2026-08-15
