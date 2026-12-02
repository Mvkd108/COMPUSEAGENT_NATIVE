# 0006. Target Windows and macOS

- Status: Accepted
- Date: 2026-12-02
- Governs: platform backends, contracts, and CI

## Context

The product started as Windows 11 x64 only. The goal is now a cross-platform agent, starting with Windows and macOS.

## Decision

- Windows 11 (x64 and arm64) and macOS (Apple silicon) are first-class targets. Linux follows later.
- Contracts, the planner, the policy, and verification stay platform-neutral. Each platform supplies a backend with the same capabilities: an accessibility snapshot (UI Automation on Windows, AX on macOS), semantic actions, input injection, window and process identity, and screen capture.
- Platform-specific fields in contracts, such as the Windows path rules in `Compuse.Requests` and the HWND hints, become one platform variant among several rather than the whole type. This happens in the next contract revision, not retroactively in the `compuse.v1` wire format.

## Consequences

- CI must eventually build and test on both Windows and macOS runners.
- The `drop_files` request contract needs a macOS path variant before macOS execution can work.

## Alternatives considered

- Windows only. Rejected: it rules out macOS users.
