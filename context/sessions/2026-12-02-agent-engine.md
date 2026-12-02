# Session 2026-12-02 — Agent engine

## Done

- Targeted research from primary sources: `docs/research/agent-engine.md`. Sources: OSWorld, WAA, UFO2, SoM, ReAct, Greshake, AgentDojo, the design-patterns paper, CaMeL, the Microsoft UIA docs, the agent-desktop README and LICENSE, and Muesli's validator.
- Design decision: ADR 0009.
- `crates/compuse-agent`:
  - Snapshot-scoped refs, with identity from the backend's opaque handle.
  - Budgeted, JSON-escaped observation.
  - Strict plan contract with batches of up to 3 actions.
  - Locally derived risk with whole-word keyword matching, and confirmation of consequential actions.
  - A stale check on later batch actions.
  - Observed-effect evidence mapped onto the four outcomes.
  - Redacted step traces.
- `crates/compuse-bench` and `perf/baseline.json`, with real measurements and a documented noise level.

## Checks run (Linux container)

- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `cargo test --workspace`: 108 passed (35 in `compuse-agent`).
- Comment ratchet: ok.

## Findings and surprises

- One test expected `scroll` on an edit field to succeed. Validation correctly rejected it, because the field does not offer scrolling. The test was fixed, and the case added as a rejection.
- A placeholder assertion that only silenced an unused import was caught by clippy and removed.
- Benchmark medians varied up to about 1.5× between processes, so the harness now reports rounds and spread, and comparisons need at least three runs.
- Request size for a 300-element window is 14.9 KB, over the 8 KB budget. Optimizing it is blocked on a live-model success-rate suite.

## Not done

- No platform backend, no model provider, no live evaluation. macOS AX research is blocked on finding a loadable authoritative source.
