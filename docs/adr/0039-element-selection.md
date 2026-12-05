# 0039. Element selection with a show escape hatch

- Status: Accepted (opt-in).
- Date: 2026-12-05.
- Governs:
  - `crates/compuse-agent/src/select.rs`: `SelectionBudget`, `score_elements`, `select_elements`.
  - `Snapshot::render_selected_into`.
  - `build_request_selected`.
  - `Command::Show` and its parsing in `plan.rs`.
  - `Engine::with_element_selection` and the `reveal` handling in `engine.rs`.
  - `SuiteOptions::select_elements` and `compuse eval --select-elements`.
  - The crowded eval tasks `todo_big_complete`, `todo_big_delete` and `notes_big_search`.
  - The `element_selection` and `model_bytes_per_step_with_selection` benchmark metrics.
- Research: `docs/research/element-selection.md`.

## Context

`model_bytes_per_step` is about 15 KB on a 300-element window, against an 8 KB budget. It is the worst metric against its budget (`docs/performance.md`). ADR 0031 candidate 2 calls for a query-conditioned selector, starting with hand-set features.

## Decision

- **Selection rule.** On screens with 80 or more elements, keep the 60 elements that score highest against the task and recent targets, plus their ancestors. Each hidden run becomes a marker line.
- **The `show` action.** A new action, `{"do":"show","ref":"eN"}`, is validated like any other: the ref must exist and no extra fields are allowed. It has no risk, never reaches the backend, and is not stored in recipes. The next request carries the full observation.
- **Hidden refs.** They stay valid targets. Validation uses the full snapshot, so every check (capability, enabled state, secrets, risk) still applies.
- **Opt-in.** Selection is opt-in until a live eval shows it does not lower `success_rate`.

## Measurement

| Measurement | Before | After |
|---|---|---|
| Benchmark request, 300 elements | 14 994 B | 4 949 B (3.0×) |
| Selection cost (p50) | — | 29 µs |
| Crowded tasks, oracle | 17.7 / 17.7 / 10.3 KB per call | 6.0 / 5.2 / 3.9 KB, same calls, all pass |
| Small tasks | — | Unchanged |

With selection off, the default path is unchanged: `build_request_with_tools` delegates to `build_request_selected(…, None)`.

## Alternatives considered

- **Conventional option: send the whole tree** with a hard element cap (today's `ObservationBudget`). It is simple, but over budget, and the cap drops elements blindly.
- **Learned ranker** (MindAct's DeBERTa, or ADR 0031's gradient-boosted trees). This is the target, but there is no labelled data yet. The hand-set scorer has the same interface, so swapping it is local.
- **No escape hatch: trust the ranker.** Rejected. Mind2Web's trained ranker still misses 11–15% at k=50, and a miss must cost one call, not the task.
- **Reveal one region instead of the whole screen.** Smaller, but deferred: regions need stable addressing across snapshots.
- **Screenshot crops (Set-of-Mark style)** instead of text pruning. Not applicable to the text-only planner contract today.
