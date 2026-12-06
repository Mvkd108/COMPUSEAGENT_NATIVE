# 0036. Query-conditioned element selector, off by default

- Status: Accepted
- Date: 2026-12-06
- Governs:
  - `compuse-agent`: `select`, `SelectionPolicy`, `RunLimits::selection`, `Snapshot::render_selected_into`, `build_request_selected`, `ReplyStatus::More` and `PlanStatus::More`, and the `more` handling in `Engine`;
  - `compuse-eval`: `add_distractors`, `run_suite_dense`, and the oracle's `more` reply;
  - `compuse run --select`.
- Implements candidate 2 of ADR 0031 with hand-set features.

Research: `docs/research/element-selector.md`.

## Decision

On snapshots with more than 60 elements, and only when `RunLimits::selection` is set (`compuse run --select`), the planner sees:
- the rails: focus, depth 0, headings, windows, navigable elements, and elements that are new or changed since the last step;
- the 30 elements that best match the task lexically, each with its nearest ancestor.

Everything else collapses to `… N hidden` markers. The planner may answer `more` (with no actions) to see the full snapshot once.

Selection affects rendering only. Validation, sealed-field rules and verification always use the full snapshot.

## Why off by default

On the oracle suite, success and planner calls stay the same, and bytes fall 2.1× to 5.1× on dense screens (table in the research note). The oracle is not a real model, though. AGENTS.md §8 keeps an innovation only once measurement shows no loss in `success_rate`. That measurement needs real model runs (OSWorld via ADR 0035), which cost money and need the owner's approval.

## Cost

- The planner contract gains the `more` status and a line that explains hidden markers. That adds 237 bytes to every request: `model_bytes_per_step` on the 300-element benchmark window rises from 14,864 to 15,101 B (+1.6%).
  - This is accepted because the same window costs 4,944 B with selection on (52 of 258 elements shown), 3.1× under the old figure, and within the 8 KB budget.
  - The contract text must be the same whether selection is on or off, so one prompt prefix can be cached.
- `select` costs about 280 µs p50 on 258 elements (`compuse-bench`, `selection`). That is under 1% of the 40 ms `observe_ms` budget.

## Rejected

- **A hard top-k cut with no way back** (Mind2Web style). About 12% of steps lose the target at k = 50.
- **A skeleton then a drill-down on every dense step.** It adds a planner call each time.
- **Selection without a changed-element rail.** Measured: it hid the status text that confirms an action, and doubled planner calls on the dense suite.
- **A byte budget that truncates from the end.** It is blind to the task.
