# 0036. Verify a task postcondition after vision-only input

- Status: Proposed
- Governs: a future evidence path for coordinate actions in `compuse-agent`
- Research: [Observable evidence after vision-only actions](../research/vision-action-evidence.md)

## Proposal

Keep the current indeterminate outcome when there is no independently observed task effect. Do not broaden `observed_effect` from coordinate input to a generic snapshot diff. An authorized coordinate action may be eligible for a future committed outcome only if a trusted verifier:

1. Binds a specific postcondition to the current task and approved app/window before acting, without reading sensitive fields.
2. Reads the corresponding precondition and proves the expected state is not already satisfied.
3. Rechecks identity and observes the expected transition with a bounded deadline, recording only a non-sensitive evidence code. Confirmation, target safety, and cancellation rules remain independent gates.

Prefer re-reading UIA or trusted app state. Events can wake bounded reads; unrelated events cannot prove a result. A deterministic app-specific visual predicate is a later candidate for non-sensitive canvases without accessible state, not a fallback to generic image differences or a model's verdict. If no trusted predicate applies, retain the existing indeterminate behavior. The fixture oracle remains test-only.

## Qualification before adoption

Compare against the current verifier in the resettable suite and an independent app. Report false commits, exact activations, verified commits, and added observation latency. Include correct and wrong targets, an unrelated concurrent change, stale windows, hover-only changes, already-true states, delayed updates, and sensitive fields. Any false commit in those negative cases blocks retention. This ADR does not change product behavior or §6.
