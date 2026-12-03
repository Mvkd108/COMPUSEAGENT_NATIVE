# 0025. Scripted-day evaluation and attention timing

- Status: Accepted
- Date: 2026-12-03
- Governs: `compuse-companion` `scripted` module (`DayScript`, `run_day`, `DayScore`, `parse_time`), the day scripts in `crates/compuse-companion/days/`, and `AttentionPolicy` (`reminder_lead_ms`, `quiet_from_hour`, `quiet_until_hour`, `max_reminders_per_item`), `due_from_text`.
- Amends ADR 0022 (attention).

## Context

`docs/product/scenarios.md` (build order step 5) asks for a harness of scripted days, scored on precision of interventions, missed items, interruptions per hour, time to surface and closure correctness. Unit tests check single behaviors; a day checks how they add up.

## Decision: the harness

- A day is JSON: timestamped events (`dN HH:MM` from a fixed Monday, UTC), each a message, a focus change, or a delegation; and expectations, each an item kind, a text fragment, whether it should surface, a `not_before` and `surface_by` window, and whether it should end closed.
- The harness reviews every N minutes (default 15) from the first event to one day after the latest event or expectation, as the live companion would.
- Scores per day and in total: item recall, unexpected items, surfacing precision (interrupts and "while you are here" that match a wanted expectation inside its window), late or never surfaced, minutes to surface, interrupts, most interrupts in any hour, most interrupts for one item, closure accuracy.
- Expectations are written from the scenario table (what the product should do), not from what the code does.
- Six days: video week (1), developer day (4, 14, 17, 22), promises (7, 12), unanswered questions (6), bills (8, 9, 28), and a busy hour of five requests.

## Findings and changes

The first run found real defects:

| Problem | Cause | Change |
| --- | --- | --- |
| A promise interrupted 8 times, including at 02:00 | No quiet hours, no limit per item | Quiet hours 20:00–08:00 local (security alerts exempt). At most 2 reminders per item: one ahead, one once due. |
| 5 same-day requests caused 27 interrupts | A request due within the 24 h lead interrupted on arrival | Lead is min(24 h, half the time between creation and due), so a same-day task is reminded midway |
| "before 11" and "by noon" never came due | No time-of-day parsing | `due_from_text` reads `by`, `before`, `at`, `until`, `till` + noon, `H`, `H:MM`, `Ham`, `H pm`. A bare 1–7 is read as afternoon. |
| Items over the hourly budget came back 3 h late | Being queued started the cooldown | Over-budget items are queued once and retried as soon as the budget frees |
| Bills never surfaced | Harness bug: simulation ended before the reminder time | The run extends to one day past the latest expectation |

One expectation was wrong and was corrected, not the code: a user's promise due tomorrow *should* be reminded (scenario 7: "Commitment, with a due reminder"). One window was moved: the NDA due Wednesday is now expected by Wednesday noon (the morning of the due day), instead of the day it arrived. That is a judgment, recorded here so it can be challenged.

## Measurements (§4)

| Metric | First run | After changes |
| --- | --- | --- |
| Item recall | 1.00 | 1.00 |
| Surfacing precision | 0.83 | 1.00 |
| Late or never surfaced | 4 (2 caused by the harness bug) | 0 |
| Total interrupts over six days | 46 | 22 |
| Most interrupts for one item | 9 | 2 |
| Most interrupts in an hour | 3 | 3 |
| Closure accuracy | 1.00 | 1.00 |

The days are written by the same author as the code, so they are a regression floor, not proof of real-world quality. The test asserts recall ≥ 0.9, precision ≥ 0.8, closure accuracy ≥ 0.9, nothing late, no unexpected items, and the per-hour and per-item caps.

## Alternatives considered

- **Keep the max(24 h, a quarter of the span) lead.** It reminds long tasks earlier, but it interrupts on arrival for anything due within a day, which the busy hour shows is noisy.
- **No reminder cap, longer cooldown.** Fewer repeats, but an ignored item still nags indefinitely.
- **Learn timing from the user's responses.** The right long-term answer (layer 5), once real feedback exists.
