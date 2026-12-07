# Product context

North star: `docs/product/owner-vision-prompt.md`.

## Thesis

COMPUSEAGENT_NATIVE is a **second brain with hands** on Windows:

1. **Best-in-market computer-use agent (Layer 1 — Hands):** A very capable, independent Windows agent that observes, plans, acts, and verifies across real apps, browsers, and external MCP tool servers — without hijacking focus/cursor in background mode, without lying about success, and with explicit confirmation gates before external actions.
2. **Active companion layer on top (Layers 2–5 — Eyes, Memory, Judgment, Personal Models):** An opt-in, private, local-first assistant that reads structured accessibility text (never screenshots), scrubs secrets before storage, encrypts its timeline at rest with Windows DPAPI, tracks parallel agent sessions (Session Switchboard) and commitments, offers to put an agent on work at the right moment, and learns repeatable routines from verified traces.

It is not a fork of TryCua Cua Driver, Microsoft Computer-Use-Agent, or any other agent framework, and it does not copy or vendor their source. It reuses maintained open-source Windows components behind narrow product-owned seams: FlaUI for UI Automation in the retained Notepad recipe, and TryCua Cua Driver as the out-of-process generic computer-control backend (MCP over stdio).

## Settled stack

- C# / .NET 10 for contracts, runtime, routing, policy, agent loop, observer/switchboard, CLI, diagnostics, managed tests, and the Cua Driver MCP adapter.
- Windows-first native implementation (`Compuse.Contracts`, `Compuse.Requests`, `Compuse.Protocol`, `Compuse.Runtime`, and `Compuse.AgentLoop` core contracts on `net10.0` where platform-neutral; Windows modules on `net10.0-windows`).
- Protobuf binary package `compuse.v1` is the canonical external result contract.
- Filesystem copy/move uses Shell `IFileOperation`; application import uses UI Automation (FlaUI) behind an allowlisted recipe catalog.
- Generic computer control (windows, capture, accessibility state, background input, browser tools) is delegated to TryCua Cua Driver 0.27.0 (MIT) through a supervised `cua-driver mcp` child process, isolated behind `IWindowsComputerDriver`.
- Multi-step execution (`Compuse.AgentLoop`) coordinates verified steps across UI actions, semantic backends, and external MCP tool servers (`IMcpToolClient`) behind an explicit external-action confirmation gate (`IExternalActionGate`) and records verified traces for replay and personal models.
- Active helper foundation (`Compuse.Observer`) provides opt-in/pausable accessibility observation policy, pre-storage secret/password redaction, Windows DPAPI-encrypted local timeline storage with recall search, and the Session Switchboard.

## Outcome vocabulary

Exactly `committed`, `refused`, `failed`, and `indeterminate`.

An OS or API success return is diagnostic evidence only. A `committed` result requires at least one `ExternalSideEffectObservation`.

## Background, foreground, and safety non-negotiables

- Background delivery is attempted first. The pointer is never moved by background operations. Foreground interaction is a separately authorized mode and is recorded when used; never a silent fallback.
- External actions (sending messages, posting, emailing, publishing, deleting external state) require explicit confirmation via `IExternalActionGate` and fail closed when denied or unconfigured.
- Observation is off by default, pausable, structured (accessibility text, never screenshots), redacted before storage, encrypted at rest with Windows DPAPI, and always tagged as untrusted data.

## Out of scope

- CUA/UFO vendoring or source copying; Cua Driver optional vision components (OmniParser, Ultralytics), cloud Fleets, Lume VMs, and remote data upload without explicit user opt-in.
- The superseded C++/Go/Hyper-V platform plan from 2026-08-15.
