# 0020. Ctrl+C cancels a run, twice stops the process

- Status: Accepted
- Date: 2026-12-03
- Governs: the Ctrl+C handler and `TerminalConfirmer` in `compuse-cli`; the `ctrlc` workspace dependency

## Context

`Engine::cancel_flag` existed, but nothing set it. Ctrl+C killed `compuse` mid-run, so the run reported no outcome and no trace.

A kill can land between an action and its verification. The user then cannot tell what happened.

## Decision

- **First Ctrl+C** sets the engine's cancel flag. The engine checks it before each step and between planning and acting. The run ends `refused` (`cancelled`), with its report and trace. Memory is saved as usual, and a cancelled run is never recorded as a recipe.
- **Ctrl+C at a confirmation prompt** counts as "no", even if the user then types `y`.
- **Second Ctrl+C** exits with status 130 (128 + SIGINT, the shell convention). This is needed because a planner request in flight cannot be interrupted and may take up to its timeout.
- **Library: `ctrlc` 3.5.3** (MIT/Apache-2.0), source read at that version.
  - It installs the handler with `sigaction` and `SA_RESTART` on Unix (through `nix`), and with the console control handler on Windows (through `windows-sys`).
  - It runs our closure on a dedicated thread, not in signal context. That makes it safe to print and to call `process::exit` there.
  - Its `unsafe` code stays inside the crate, so `compuse-cli` keeps `forbid(unsafe_code)`.

## Verification

This was a live run on Linux, against headless Chrome and a local planner that takes 3 s per reply:
- After one SIGINT, the run ended `refused (cancelled)` at 3.0 s, with no action executed.
- After two SIGINTs, the process exited with status 130.

Windows and macOS are untested until live testing resumes.

## Alternatives considered

- **`signal-hook`.** It is Unix-only, so Windows would need hand-written `SetConsoleCtrlHandler` code with `unsafe` in the CLI.
- **Hand-written `sigaction` and console handler.** This needs `unsafe` in the CLI, and duplicates a maintained crate.
- **Abort the in-flight HTTP request on the first Ctrl+C.** `ureq` has no cancellation handle. This is deferred; a per-request timeout already bounds the wait.
