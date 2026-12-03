# 0019. Muscle memory: verified recipe replay

- Status: Accepted
- Date: 2026-12-03
- Governs:
  - `RecipeBook`, `Recipe`, `RecipeStep`, `StoredAction`, `TargetSignature`, `Replay` and `normalize_task` in `compuse-agent` (`memory.rs`);
  - the replay path in `Engine::drive`, and `StepTrace::from_memory`;
  - `run_suite_with_memory` in `compuse-eval`;
  - `--memory` and `--passes` in `compuse`.

Research: `docs/research/muscle-memory.md`.

## Context

People repeat tasks. Every repeat currently pays full planner latency and tokens, even though the agent already solved the task and verified the result. Planning dominates step latency (`docs/performance.md`).

## Options (§8)

- **Conventional:** store past trajectories or induced workflows, and give them to the model as context [AWM, Synapse]. This raises success but keeps one model call per step, and adds prompt bytes.
- **Direct replay (adopted):** after a committed run, store the steps that executed, keyed by normalized task and application. On a repeat, each stored step is resolved against the live snapshot and fed to the engine as if it were a plan.
  - The model is not called.
  - When a target cannot be resolved, or the plan fails validation, replay is abandoned and the model takes over from the current state.
- **Fuzzy retrieval plus replay:** rejected, because a near match could act on the wrong task.
- **Prompt-exemplar fallback:** deferred. It combines both approaches when exact replay does not apply.

## Decision

- **Recording:**
  - Only runs ending `committed` are recorded.
  - A recipe holds only the actions whose traces ended Verified or Unverified. Rejected or stale steps are excluded.
  - A run that replays fully with zero model calls increments `successes`. Any other committed run re-records the recipe.
- **Targets** are stored as `(role, name, occurrence)`, not as snapshot refs or OS handles. Refs and handles do not survive across runs.
- **Replay gates are unchanged.** Every replayed plan passes `parse_plan` (policy, capabilities, password rules), risk derivation, user confirmation, and post-action verification. A remembered destructive action is still confirmed every time.
- **Abandonment:**
  - Replay is abandoned when a step cannot be resolved, when the plan is rejected, or when an action goes stale.
  - A rejected memory plan does not count toward the consecutive-rejection limit, because the model never produced it.
- **Matching** is exact on whitespace-collapsed lowercase task text and the lowercase application id.
- **Storage:**
  - Memory is opt-in (`--memory FILE`) and stays local.
  - The file holds task text and typed values, so it is written to a staging file with mode 0600 on Unix, synced, then renamed into place.
  - It is user data, not diagnostics. Nothing from it enters diagnostics. Password fields are never typed into, so they never appear in it.
- **Traces:** every replayed step is marked with `from_memory` and `request_bytes = 0`. The evaluation runner counts it as a memory step, not a planner call.

## Measurement

- Simulated suite, oracle planner, `compuse eval --provider oracle --passes 2 --memory FILE` on the development container.
  - First pass: success 100%, mean planner calls 2.00, memory steps 0.
  - Second pass: success 100%, mean planner calls 0.09, memory steps 28.
  - The one remaining call is the single task whose correct outcome is not `committed`, so it is never remembered.
- In the test `a_second_pass_replays_from_memory_without_calling_the_model`, the second pass uses a planner that would fail every task, so success proves the replay.
- A changed label (`Search` to `Find`) makes replay fall back to the model after one step, and the run still commits (`a_changed_interface_abandons_replay_and_falls_back_to_the_model`).
- Live latency savings will be measured once live testing resumes. On the simulated suite, each avoided call removes one full planner round trip.

## Consequences

- The memory file can grow without bound. Pruning by age or success count is future work.
- An interface that changes the meaning of an element while keeping its role and name could mislead replay. Verification still catches a missing effect, and confirmation still guards risky actions.

## Alternatives considered

See Options. Rejected and deferred ideas are listed there so they are not re-proposed blindly.
