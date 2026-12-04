# 0038. Fixes from the hardest-task walkthrough

- Status: Accepted.
- Date: 2026-12-04.
- Governs:
  - `crates/compuse-companion/src/time.rs`: `time_of_day`, `clock_at` and `Clock::previous_working_day_start`.
  - `crates/compuse-companion/src/detect.rs`: `is_follow_up`, `is_partial_delivery`, `Proposal::follow_up` and the "change" action verb.
  - `crates/compuse-companion/src/world.rs`: `World::{raise, job_for, propose, close_by_user_activity}`, `Item::{job, raised_ms, deliveries}` and `JOB_WINDOW_MS`.
  - `crates/compuse-companion/src/attention.rs`: `AttentionPolicy::undated_request_ms`, follow-up surfacing, deadline notice and the commitment queue wording.
  - `crates/compuse-companion/src/delegate.rs`: `Prepare`, `Brief::{prepare_for, for_job}`, `Brief::{prepare, earlier}`.
  - `compuse delegate`: prepare-step check.
  - `crates/compuse-agent/src/element.rs`: `RawElement::{is_payment_card_field, is_secret}`, together with its use in `observation.rs`, `plan.rs`, `goal.rs` and `compuse-observer`.
- Research: `docs/research/hardest-task-gaps.md`.

## Context

`docs/product/hardest-task.md` walked one client job through the system and listed ten fixes. This ADR covers fixes 1–9. Fix 10, Electron accessibility, needs a real machine.

## Decision

1. **Times without a cue word.** "Friday 3pm", "3 pm", "3:30pm", "noon" and "midday" are read without "at" or "by". A bare number with no am/pm and no cue word is never read as a time.
2. **Closure.** A file sent in the thread still closes a commitment. It closes a request only if the user's message does not say the delivery is partial. Otherwise the request records progress and stays open.
3. **Jobs.** A new request from the same person, in the same thread, links to an earlier request that is still open or was closed within 7 days. It inherits that request's due date when it has none, and its brief (`Brief::for_job`) lists the job's earlier items and the files already sent. Requests no longer merge into an open request unless the wording is identical.
4. **Undated requests** get one nudge after 4 hours with no progress.
5. **Follow-ups** ("any chance you looked…", "any update", "just checking" and similar) raise the newest open item in that thread. The raise surfaces once outside quiet hours, even past the reminder cap. No new item is created.
6. **Deadlines** (bills, trials) become due for a reminder from 08:00 on the working day before they are due, as well as through the usual lead time.
7. **Commitments** are queued as "You promised X: …".
8. **Prepare steps.** A link in a brief becomes a `Prepare` step: a computer-use task that downloads it into the job folder under a sanitised file name. `compuse delegate` prints the task and asks before starting if a prepared file is missing. It does not run the browser agent itself yet.
9. **Payment-card fields** count as secret, just as password fields do. Their value is dropped at snapshot build, so the planner sees "password". Plans that type into them are rejected (`PasswordTarget`), goals do not match them, and the observer drops them. They are identified by the HTML autofill names `cc-number`, `cc-csc`, `cc-exp*` and `cc-type`, or by labels such as "card number", "CVC", "security code" and "expiry".

## Measurement

| Measurement | Before | After |
|---|---|---|
| client-week day | closures 2/3, 6/8 useful, 4 missed | closures 3/3, 11/11 useful, 0 missed; moved into `days/` |
| The other 7 days | — | Unchanged |
| `snapshot_build` p50 | 33 µs | 37 µs |
| Two-step engine run p50 | about 200 µs | 214 µs |

- **The regression is accepted.** About 4 µs per snapshot buys a §6 invariant: the agent never types card data. That is small next to the live observe cost.
- **The first implementation cost more.** It allocated per element and took 137 µs, so it was rewritten.

## Alternatives considered

- **A separate `secret` render label for card fields** instead of reusing "password". Rejected for now: the planner contract already treats "password" as "never type", and a second label adds no safety.
- **Parsing the parts of a request** ("Spanish captions", "final cut") and closing when every part is covered. This is the better long-term rule, but it needs a model or a much richer parser. Kept as the open item; the partial-delivery cue is the conservative first step.
- **Merging revisions into the original request.** Rejected: the revision has its own deliverable and must be tracked and closed on its own.
- **Running the browser agent automatically for prepare steps.** Deferred until a live browser test exists, because downloading from a signed-in account is an external action.
