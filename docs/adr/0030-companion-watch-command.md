# 0030. `compuse companion watch`: consent per run, memory only, nudges to the terminal

- Status: Accepted
- Date: 2026-12-03
- Governs: `crates/compuse-cli/src/watch.rs` and the `companion watch` command.

## Context

The watchers (ADRs 0028 and 0029) and the companion (ADR 0022) need a first end-to-end entry point that the owner can run on a real machine when testing starts. Encryption at rest is still open, so nothing observed may be written to disk yet.

## Options (§8)

- **Conventional: a background service with a settings screen.** Out of scope until the core loop is proven live.
- **Watch every allowed app at once.** This needs process enumeration and per-app consent storage. Deferred.
- **Adopted: one foreground target per run.**
  - The user focuses the window (Windows) or brings the app to the front (macOS).
  - The command names the app and asks before watching. Consent covers only that app and only that run.
  - Observations go through `Companion` in memory. Interventions are printed as `[now]`, `[here]` or `[later]`, followed by the message and the offers.
  - The command stops on Ctrl+C or after `--minutes` (default 60).

## Decision

- **Nothing is persisted.** The final summary contains only counts:
  - lines, items, nudges;
  - reads, refused reads, password fields skipped.
  - No text goes to diagnostics (`AGENTS.md` §6).
- **Printed nudges are for the user's own terminal.** They contain redacted text the user is already looking at.
- **Time zone.** `--utc-offset` sets the local time zone for due times and quiet hours. The OS time zone is not read yet.
- **Testable core.** The loop (`follow`) takes a channel, a stop predicate and a clock, so it is tested on Linux. The platform `start` functions are compiled only on their platform: CI builds them. They cannot be type-checked on Linux, because a dependency needs a Windows C toolchain.

## Open

- Live run on Windows and macOS, once testing starts.
- Persisting the world, which needs encryption at rest first.
- Acting on offers (delegate, draft) from inside `watch`.
