# 0036. Change observations over one conversation

- Status: Accepted, opt-in. It becomes the default only after a live run shows no loss in `success_rate`.
- Date: 2026-12-04.
- Governs: `StableRefs` and `Snapshot::render_changes_into` (`crates/compuse-agent/src/observation.rs`); `Exchange`, `PlannerRequest::earlier`, `fresh_len`, `full_observation` and `build_followup` (`request.rs`); `Engine::with_change_observations` and `MAX_CONVERSATION_TURNS` (`engine.rs`); the conversation bodies in `compuse-anthropic` and `compuse-openai`; `SuiteOptions` and `compuse eval --observe-changes`.
- Research: `docs/research/change-observations.md`.

## Context

Idea 2 of ADR 0032. Every step sent the whole observation: 15 037 bytes on the 400-element synthetic window, against a budget that `docs/performance.md` tracks as bytes and tokens per step. Most of each observation repeats what the model saw a step earlier.

## Decision

- Refs stay stable within a run, keyed by element handle.
- After the first model call, each request sends only:
  - the new history entries;
  - the removed refs;
  - the added or changed lines, each anchored to its predecessor.
- The rules for falling back to a full observation are in the research note.
- Earlier turns are resent so the model keeps context. Claude requests set top-level automatic `cache_control`.
- `PlannerRequest::full_observation` rebuilds the full observation from the turns. A test proves it is byte-identical to the full render across additions, removals, changed values and injected text. The oracle planner uses it.
- Password lines render as before (`password`, no value), so change lines never carry a password.

## Measurement

**`cargo run --release -p compuse-bench`, synthetic 400-element window, second model call:**

| | New bytes | Total bytes sent |
|---|---|---|
| Full observation (before) | 15 037 | 15 037 |
| Change observation | 262 | 15 332 |

- New bytes are 57× smaller.
- Total bytes are 2% larger, because earlier turns are resent. Per [CACHE], those are billed as cache reads at a fraction of the input price. Live cache hits are not yet measured.
- Local engine time for a two-step run: 198.77 µs p50 for full observations against 428.4 µs with changes (spread up to 1.07), so about 0.2 ms more. That is negligible next to a model call, and a candidate for caching the previous snapshot's lines.

**`compuse eval --provider oracle`, 11 simulated tasks of about 10 elements:**

| | success_rate | Bytes per call | New bytes per call |
|---|---|---|---|
| Full, with goals | 100% | 1 551 | 1 551 |
| Changes, with goals | 100% | 1 685 | 1 192 |
| Full, `--no-goals` | 100% | 1 564 | 1 564 |
| Changes, `--no-goals` | 100% | 1 772 | 933 |

- On these tiny apps the fixed system prompt dominates, so the gain is smaller than on real windows.

## Alternatives considered

- **Conventional: a full observation every step (stateless).** Simple, but its bytes scale with window size on every step.
- **Message threads (beta).** Would also shrink total bytes on the wire. Deferred: beta, not ZDR-eligible, needs a replay path.
- **Deltas without stable refs.** Unsafe: unchanged elements would shift numbers. Rejected.
- **Model-declared expected changes, sending only surprises.** The roadmap's original form. Not built: a local effect check already exists, and the change list is already small. Unmeasured.
