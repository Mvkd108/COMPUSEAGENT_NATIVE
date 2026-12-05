# 0040. Cheap planner with frontier escalation on local checks

- Status: Accepted (opt-in).
- Date: 2026-12-05.
- Governs:
  - `crates/compuse-agent/src/escalate.rs`: `EscalatingPlanner`, `Escalation`, `EscalationStats`.
  - `Planner::{escalate, escalation_stats}`, and the engine's calls to them in `engine.rs` (rejection, give-up, done without the goal, batch without effect).
  - `--escalate-to` / `--escalate-model` (`crates/compuse-cli/src/providers.rs`).
  - `FaultyOraclePlanner` and `--provider faulty-oracle`.
  - `TaskReport::frontier_calls` and `SuiteReport::frontier_call_share`.
- Research: `docs/research/escalation.md`.

## Context

ADR 0031, candidate 1: run every step on a cheap model and use a frontier model only when needed. This targets dollars per task.

## Decision

- **Escalation hook.** `Planner` gains `escalate(reason) -> bool`, which defaults to `false`, and `escalation_stats()`. The engine calls `escalate` when:
  - a plan is rejected;
  - the planner gives up;
  - the planner says done while a declared goal is unobserved;
  - no action in a batch had an observed effect.
- **Re-plan on escalation.** For give-up and early done, a `true` answer makes the engine re-plan instead of ending the run.
- **Routing.** `EscalatingPlanner` routes the next call to the frontier model. A cheap-model error goes to the frontier model within the same step. After two escalations it stays on the frontier model.
- **Plain planners are unchanged.** They never escalate, so behaviour and every existing test are unchanged.
- **Safety is unchanged.** Validation, confirmation and secret-field rules apply to both models' replies identically.

## Measurement

On the simulated suite, with a planner wrong on 1 call in 2:
- success 92.9% → 100%;
- 22.2% of calls went to the frontier model (33.3% without goals).

With 1 call in 3 wrong, 12.5% of calls went to the frontier model, and success was 100% both ways. Full table in the research note. Real-model cost and success are unmeasured; a paid run needs owner approval.

## Alternatives considered

- **Conventional option: one frontier model on every step.** Highest success per step, about 10× the cost (ADR 0031).
- **Frontier model on every call after the first escalation.** Simpler, but it wastes the cheap model after a single slip. Chosen instead: per-step, then sticky after 2.
- **A learned cascade scorer (FrugalGPT).** Needs labelled outcomes; deferred until real runs exist.
- **Best-of-N cheap samples before escalating** (ADR 0031, candidate 5). Costs N cheap calls and is unproven at plan level; deferred.
