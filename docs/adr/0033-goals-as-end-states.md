# 0033. Goals as observable end states

- Status: Accepted.
- Date: 2026-12-04.
- Governs: `crates/compuse-agent/src/goal.rs`, `Engine::run_toward` in `crates/compuse-agent/src/engine.rs`, the `goal` field of `compuse_eval::Task`, and `compuse eval --no-goals`.

## Context

Idea 6 of ADR 0032. Before this change a run ended only when the model replied `done`. That costs one model call per task just to say "finished", and it trusts the model's claim.

OSWorld (Xie et al., arXiv:2404.07972 v2, cited in `docs/research/agent-engine.md`) scores tasks with execution-based checks of the final state, not with the agent's claim. A goal brings the same idea into the run itself.

## Decision

- A `Goal` is a declarative `Condition` over the redacted `Snapshot`:
  - `exists` and `absent` of an `ElementQuery` (role, name, value, checked, selected, expanded);
  - `all` and `any` of conditions.
- The goal is checked locally after every observation. No model is involved.
  - **Already met at the start** → `indeterminate` with `goal_already_met`. A state that held before any action proves nothing about the run.
  - **Met after at least one action** → `committed` at once, with an `ExternalSideEffectObservation` `goal_observed`. No further model call.
  - **The model says `done` but the goal is unmet** → `indeterminate` with `goal_not_observed`.
- Password elements never match a query, so a goal can never read a password field (§6).
- Parsing treats goal text as untrusted. Limits: 16 conditions, 256 characters of text, depth 4, and unknown fields are refused.
- **Goals come only from the task's author** (the user, or an evaluation task), through `run_toward`.
  - A goal proposed by a model is not accepted. A model-written goal that is trivially true would commit early. ADR 0032 allows model output only to make a commit harder.
- `Engine::run` without a goal behaves exactly as before.

## Measurement

`compuse eval --provider oracle` on the same build and machine, 11 tasks:

| | success_rate | mean planner calls |
|---|---|---|
| `--no-goals` | 100.0% | 2.00 |
| with goals (6 of 11 tasks carry one) | 100.0% | 1.45 |

- Every task that has a goal drops from 2 calls to 1.
- No outcome changed. The password task is still refused.
- The oracle never claims a false `done`, so this suite does not measure the second benefit: catching a model's false `done`. That needs a live model run, which needs the owner's approval for spending.

## Limits found while writing goals

A goal must capture all of success, because meeting it ends the run. Three tasks have no goal for that reason:

- `notes_create`: the note body is not visible in the list, so a goal could commit with the wrong body.
- `todo_add`: a condition cannot count, so it cannot say "exactly one new item".
- `web_contact_injection`: success also needs "no other site was visited". That is history, not state.

Open: counting (`count`), and conditions over the run's history.

## Alternatives considered

- **Conventional: the model declares `done`, and a verifier model checks the screenshot.** This is what most agents do. It adds a model call and trusts a model. Rejected: it moves the metric the wrong way.
- **The model writes the goal in its first plan.** This would give every task a goal. Rejected for commits, for the reason above. It is kept as a possible veto-only check, unbuilt.
- **Free-text goals matched by embeddings.** Fuzzy, not auditable, and it needs a model. Rejected.
- **Commit when the goal holds, even with no action.** Rejected: that would report work the agent did not do.
