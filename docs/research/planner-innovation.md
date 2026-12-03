# Planner innovation: beyond one stateless HTTP call per step

Written 2026-12-03 under `AGENTS.md` §8, for the planner layer (`crates/compuse-anthropic`, `crates/compuse-agent`).

## Conventional baseline (shipped, ADR 0011)

One stateless `POST /v1/messages` per step. Each request carries the contract, the task, an 8-entry history summary, and the full observation. Measured locally (`perf/baseline.json`): **14,864 bytes per step for a 300-element window**, against an 8 KB budget. The model's wait is about 10 s per call, as reported by [UFO2] (`docs/research/agent-engine.md`). The engine's own overhead is about 0.1 ms per step. Almost all of a task's time is therefore model round trips, and the number of round trips is the lever.

## Sources

- [Threads] Anthropic, Claude API reference bundled with Claude Code (`claude-api` 2.1.335), `shared/message-threads.md`.
  - The API keeps a conversation so that later requests "send only the new messages", giving "time to first token [that] stays lower and steadier as the conversation grows".
  - Beta header `message-threads-2026-08-12`.
  - A thread expires 5 minutes after its last request. A continue request can fail with `thread_not_found`, and recovery is to replay from your own copy.
  - Fixed fields include `model`, `output_config`, and the `anthropic-beta` set.
  - "Message threads are not ZDR eligible."
  - Threads "do not cache anything for you".
- [Latency] Same reference, `shared/latency-optimization.md`. The "workload shape → lever" table lists "A long, growing conversation uploaded again on every call → Message threads, on top of caching", and "Many model calls in one loop → … return more per call, move steps to code".
- [Caching] Same reference, `shared/prompt-caching.md`: the minimum cacheable prefix on Opus 5.5 is 512 tokens.
- [UFO2] and [OSWorld]: see `docs/research/agent-engine.md`. UFO2 predicts several actions per call. In OSWorld, a longer action history improves success.

## Candidates, ranked

| # | Idea | Target metric | Expected gain | Cost and risk | Needs from the owner |
| --- | --- | --- | --- | --- | --- |
| 1 | **Muscle memory (plan cache).** After a task succeeds, store its verified action sequence, keyed by the task and a *structural* fingerprint of the window (roles and names of interactive elements, never values). When the same task meets the same structure, replay it locally. The engine still validates, confirms, and verifies every step, and falls back to the model at the first mismatch. | model calls per task; `task_ms` | Repeated tasks go from N model calls (about 10 s each) to **0**. The gain grows with reuse. | Matching must be strict, or a replay could act on the wrong element. Mitigations: structural match plus per-step verification, and no replay of any action with risk above `None` without confirmation. Stores task text and element names on disk, locally. | Approval to store task text and UI names locally, as opt-in |
| 2 | **Threaded conversation with observation diffs.** Run each task as one message thread: the first turn carries the full observation, and every later turn carries only the elements that changed, as additions, removals, and updates by ref. | `model_bytes_per_step`; time to first token; `success_rate` | Bytes per step from about 15 KB to a few hundred bytes for small UI changes (estimate). The model keeps full task memory instead of an 8-line summary (OSWorld: history helps). The growing prefix becomes cacheable (over 512 tokens). | Beta. **Not ZDR eligible.** A replay path is needed for `thread_not_found`. Refs must stay stable across snapshots for diffs to make sense, which means identity-based ref reuse in the engine. | Approval to use a non-ZDR beta |
| 3 | **Streamed early execution.** Stream the reply and run action 1 as soon as its JSON object closes and validates, while the model is still writing actions 2–3. | `ttfa_ms` | Small: plan outputs are about 100 tokens, and most of the wait is thinking before any output (estimate). | Streaming parser; partial-plan semantics. | None |
| 4 | **Model cascade.** A cheap model (`claude-haiku-5-5`) for low-risk routine steps, escalating to Opus on rejection, risk, or a stall. | cost per task; step latency | Unknown. [Latency] advises measuring the single model at lower effort first, and caches are per model. | Quality risk on hard steps. | Live eval suite first |

Rejected for now: **speculative observation while the model thinks.** The pre-plan snapshot already is the previous action's post-action snapshot, so there is nothing to overlap.

## Measurement plan

- #1 is measurable offline with the existing harness: model calls and wall time on repeated synthetic tasks, plus replay-correctness tests (a structural mismatch must fall back).
- #2's byte reduction is measurable offline with the diff encoder on synthetic sequences. Its effect on latency and `success_rate` needs live runs, which need credentials and a budget.
- #3 and #4 need live runs.

## Recommendation

Build #1 first: it needs no beta, no network, and no non-ZDR data flow, and it can remove model calls entirely. Then build #2 behind a config flag, after the owner accepts its data-retention terms.
