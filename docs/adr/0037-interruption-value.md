# 0037. Interruptions priced by learned value

- Status: Accepted.
- Date: 2026-12-04.
- Governs: `Response`, `ResponseCounts`, `stakes`, `Attention::record_response`, `Attention::interrupt_value`, and `AttentionPolicy::{learn_from_responses, interrupt_cost_permille}` (`crates/compuse-companion/src/attention.rs`); `Companion::respond` (`companion.rs`); script `respond` events (`scripted.rs`); `compuse companion day --no-learning`; `days/learned-noise.json`.
- Research: `docs/research/interruption-value.md`.

## Context

Idea 9 of ADR 0032. The companion interrupted with fixed rules, so a sender the user always dismisses kept interrupting.

## Decision

- Responses update counts per (kind, sender).
- An urgent item interrupts only if `stakes × P(act) ≥ 0.3`. Otherwise it is queued.
- Security alerts always interrupt.
- Learning is on by default, and `--no-learning` restores the fixed rules for comparison.

## Measurement

`compuse companion day crates/compuse-companion/days/*.json`, same build:

| Day | Learning off | Learning on |
|---|---|---|
| `learned-noise` (new) | 5/5 found; 8 interruptions, of which 4 unwanted | 5/5 found; 4 interruptions, 0 unwanted; Ana's request on time |
| The 6 existing days | Unchanged | Identical numbers (no responses in those scripts) |

- The new day was written to test this rule, so it shows that the mechanism works, not that it helps on real traffic. Measuring real benefit needs real response logs.

## Alternatives considered

- **Conventional: fixed budgets and cooldowns only (before).** Simple, but blind to what the user actually wants.
- **A text classifier.** No training data, and opaque. Rejected.
- **Hiding low-value items.** Rejected: they are queued instead.
- **Horvitz-style expected-utility thresholds.** Probably the same family as this rule, but the paper could not be retrieved, so the comparison is open.
