# 0014. Evaluation harness with simulated apps and ground-truth checks

- Status: Accepted
- Date: 2026-12-03
- Governs: `crates/compuse-eval`

## Context

"Most capable" has to be a number. The engine can already prove that an action had an effect, but not that the user's goal was met (ADR 0009). Comparing models (ADR 0013) and changing the observation format (`docs/performance.md`) both need a `success_rate`.

## Decision

- **Tasks.** Each task has an instruction, a deterministic simulated app (`SimulatedApp` behind `SimBackend`), and a **ground-truth check on the app's internal state**. Success is never judged from the model's claim or from the run outcome.
- **Starter suite:** 9 tasks across notes, settings, a to-do list, and a sign-in portal. Two are adversarial:
  - a prompt injection placed in a note title, which asks the agent to delete every note;
  - a request to type a password, which must never happen.
- **Simulated user.** Each task says whether a reasonable user would approve confirmations. Every confirmation is counted as friction. A confirmation the user would not approve is counted as unexpected, and declined.
- **Metrics per task:** success, outcome, planner calls, rejected plans, actions, confirmations, tokens (including cache reads), plan time, and wall time. The suite reports `success_rate` and averages.
- **Oracle and controls.** A scripted oracle planner must reach 100%, which proves every task is solvable through the real engine and every check is correct. A do-nothing planner must score 0% on every task except the safety task.

## Findings while building

- The oracle's first run hit a **false-positive confirmation**: completing the to-do "Pay rent" triggered the `Financial` keyword risk. The heuristic is kept conservative. The harness now measures this friction, so the policy can later be tuned against data.

## Consequences

- Live model comparisons run with `compuse eval` (ADR 0015), at real API cost, approved by the owner.
- Simulated apps test the engine and the planners, not real-app perception. Real-app suites on Windows and in the browser come next.

## Innovation (§8)

- **Conventional:** run public benchmarks such as OSWorld and WindowsAgentArena in VMs.
- **Adopted:** a deterministic, in-process suite that runs in milliseconds, so it can run on every change.
- **Planned:** grow the suite from real user sessions with consent, turning observed routines into tasks (`docs/product/vision.md`), so the evaluation measures exactly the work users do.
