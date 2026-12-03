# Session 2026-12-03 — Claude planner

## Done

- Confirmed that the Windows backend commit passed CI on `windows-latest`, `ubuntu-latest`, and `macos-latest`.
- Research: `docs/research/anthropic-planner.md`. Sources: the Claude API reference bundled with Claude Code (`claude-api` skill 2.1.335) and the `ureq` 3.5.2 source.
- ADR 0011.
- `compuse-agent` interface changes:
  - `PlannerRequest.system` is now separate from `text`.
  - `Planner::plan` returns `PlannerReply`, with text and token usage.
  - New `PlannerError::Rejected` and `PlannerError::Truncated`.
  - `StepTrace.tokens`.
- `crates/compuse-anthropic`:
  - Raw HTTP over `ureq`, with `anthropic-version` 2026-10-21, model `claude-opus-5-5`, and effort `medium`.
  - `output_config.format` set to the plan JSON schema.
  - `fallbacks: "default"` only for models that support it.
  - Retries on 408, 429, 5xx, 529, timeouts, and connection errors, honoring `retry-after`.
  - A redacted credential `Debug`.
- 12 mock-server tests and `examples/plan_once.rs`.

## Findings

- A replacement during the interface change silently failed to apply, because rustfmt had reflowed the target lines. The contract would have been sent twice. The benchmark showed 15,886 bytes instead of 14,864. The edit was fixed, and a regression test now asserts that the contract is sent once.
- The contract is below the 512-token caching minimum, so `cache_control` is not sent. This is to be confirmed with `plan_once`.

## Checks run (Linux container)

- fmt clean; clippy clean on the host and on `x86_64-pc-windows-msvc`.
- `cargo test --workspace --locked`: 130 passed.
- Comment ratchet: ok. Python lint tests: OK.

## Not done

- No live API call: it needs the owner's credentials and costs money.
