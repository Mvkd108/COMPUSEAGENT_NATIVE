# 0032. Delivery closure, linked jobs, follow-ups and notice by kind

- Status: Accepted
- Date: 2026-12-06
- Governs: `compuse-companion`:
  - `due_from_text` and `time_of_day` in `time.rs`;
  - `World::close_by_user_activity` and `World::propose` in `world.rs`;
  - `Item::linked_to` and `Item::follow_up_ms`;
  - `is_partial_delivery` and `is_follow_up` in `detect.rs`;
  - `AttentionPolicy::undated_request_idle_ms`, `Attention::notice_from` and the queue wording in `attention.rs`;
  - `days/client-week.json`.
- Amends ADR 0022 and ADR 0025.

Research: `docs/research/companion-closure-and-time.md`.

## Context

The hardest-task walk-through found seven companion defects (fixes 1–7 in `docs/product/hardest-task.md`).

## Decision

1. **Times after a day.** A number is read as a time when it follows a cue word, carries am/pm, is noon or midday, or sits next to a day word (Duckling's latent-hour rule).
2. **Closure by delivery.**
   - A file or link the user sends closes their open commitments in that thread.
   - It closes a request only when neither the message, the file name, nor a commitment it closes is marked partial ("first", "draft", "v1", "for now" and so on).
   - Otherwise the request records progress.
3. **Linked jobs.**
   - A request from the same person in the same thread, arriving an hour or more after an earlier request, becomes a new item with `linked_to` set to that job. The earlier request must be open or closed within the last 7 days.
   - The new item inherits the job's due time when it gives none.
   - Inside the hour, messages still merge into one item.
4. **Requests with no due date** interrupt once after `undated_request_idle_ms` (1 day) with no progress.
5. **Follow-ups.** A follow-up phrase from the same person raises their open request or question (`follow_up_ms`) instead of creating a new item. The follow-up allows one reminder beyond the per-item cap.
6. **Notice by kind.** A deadline (bill, trial, renewal) is raised no later than 08:00 on the working day before it is due. Requests and commitments keep the lead from ADR 0025.
7. **Voice.** A queued commitment reads "You promised {who}: …", never "Noted from {who}: …".

## Alternatives considered

| Option | Why not |
|---|---|
| Bare numbers as hours everywhere | It misreads "60 seconds" and "2 more slides". |
| Require user confirmation for every request closure | Too much friction. A final delivery is common and unambiguous. |
| Merge every later request into the open one | The revision disappears into the job's evidence, with no reminder of its own. |
| Model-judged completeness, follow-ups and linking | No labelled data to measure them with yet (AGENTS.md §8, step 4). It stays a proposal for layer 5. |
| A fixed 48 h lead for deadlines | It doesn't handle weekends: a bill due on Monday would be raised on Saturday. |

## Measurements (§4)

Scripted days, `compuse companion day crates/compuse-companion/days/*.json`, on the same machine, before and after:

| Metric | Before (seven days, client week in `days-open/`) | After (client week in `days/`) |
|---|---|---|
| Item recall | 1.00 | 1.00 |
| Surfacing precision | 28/30 = 0.93 | 33/33 = 1.00 |
| Late or never surfaced | 3 | 0 |
| Wrong closures | 1 | 0 |
| Unexpected items | 1 | 0 |
| Total interrupts | 30 | 33 |
| Most interrupts in an hour | 3 | 3 |
| Most interrupts for one item | 2 | 3 (the PR request after Priya's follow-up) |

The three extra interrupts are the revision, the job request near its due time, and the PR follow-up. Each is wanted in the client-week script. The other six days are unchanged.

The days are still written by the code's author, so they are a regression floor, not proof of quality.
