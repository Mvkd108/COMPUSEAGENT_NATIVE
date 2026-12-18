# Replanning after an unverified coordinate click

**Question:** Can we reduce duplicate activations without treating input delivery, a visual change, or a model's verdict as proof of completion?

## Sources

- Microsoft Research et al., [UFO²: The Desktop AgentOS](https://arxiv.org/html/2504.14603v2) (2025, arXiv v2), batch-inference algorithm: predict several actions, then validate each control in the current context and stop the batch early if validation fails. This keeps batching for controls that can be revalidated; it does not establish a rule for a successful but unverified coordinate click.
- Agashe et al., [Agent S2](https://arxiv.org/html/2504.00906) (2025, arXiv v1) and [S2 worker](https://github.com/simular-ai/Agent-S/blob/main/gui_agents/s2/agents/worker.py): the worker gives the latest screenshot to the action generator and, when enabled, to the reflection model. It returns one dispatched action per turn. Reflection can revise an action after feedback, not guarantee that a click will never recur.
- Xie et al., [OSWorld](https://arxiv.org/html/2404.07972) (2024, arXiv:2404.07972), interaction loop: an action produces a new partial observation for the next step. Benchmark success is evaluated separately from the agent's termination signal. The benchmark's observation cadence is not a duplicate-suppression mechanism.
- ByteDance Seed and Tsinghua University, [UI-TARS: Pioneering Automated GUI Interaction with Native Agents](https://arxiv.org/html/2501.12326) (2025, arXiv:2501.12326), reflection tuning: recovery traces train the agent to reassess intermediate outcomes and correct mistakes. The paper even illustrates retrying a click after recovery, rather than hard-blocking retries.

## Candidates

1. **Batch boundary plus visual recheck (prototype).** Compuse already obtains a new UIA snapshot after every action, but a coordinate has no stable UIA identity to revalidate. After an executed click remains unverified, discard remaining actions in that batch, stop recipe replay, and ask for a new plan using the post-click UIA snapshot and a fresh screenshot where available. Tell the planner not to use uncertainty alone as grounds to retry. This guarantees at most one coordinate click from the original batch after its first unverified click, while allowing recovery on later steps. It can cost an additional model call when the discarded actions were necessary. Neither the screenshot nor a planner `done` becomes evidence.
2. **At most one coordinate dispatch for an explicitly single-activation task.** Enforce a run-scoped budget only for a trusted task shape that explicitly authorizes one attempt. This would prevent even cross-step duplicates and save follow-up calls, but a miss would be unrecoverable and arbitrary task text cannot safely establish a universal single-attempt policy. Do not apply this constraint to general tasks.

The first candidate targets the two-click batches observed in the fixture without eliminating recovery. The second gives a stronger duplicate bound at the cost of successful recovery. Neither alters [§6](../../AGENTS.md#6-product-invariants), validation, confirmation, or the evidence predicate. No source code was copied.
