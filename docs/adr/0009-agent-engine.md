# 0009. Platform-neutral agent engine

- Status: Accepted
- Date: 2026-12-02
- Governs: `crates/compuse-agent`
- Research: `docs/research/agent-engine.md`

## Context

The product needs a computer-use loop that keeps Muesli's safety model while fixing its blindness: names are never sent, elements without a unique AutomationId are dropped, it has five action kinds, it keeps no memory of earlier steps, and it makes one model round trip per action. The loop must stay independent of platform backends (UI Automation, AX) and model providers, so that it can be tested deterministically on any OS.

## Decision

### Shape

- The engine is synchronous and has no async runtime. Backends and planners are traits:
  - `Backend::snapshot` returns raw elements for the approved window.
  - `Backend::perform` acts on an opaque element handle.
  - `Planner::plan` receives the request text and returns the model's raw reply.
- Each implementation enforces its own I/O timeouts. Between calls, the engine checks a run deadline and a cancellation flag.

### Observation

- The engine numbers the elements of each snapshot `e1…eN` and assigns the snapshot an id `sN`. Refs are valid only within their snapshot.
- Element identity is the backend handle (`ElementHandle`, opaque bytes), compared only for equality. On Windows, this is the UIA RuntimeId, used the way the UIA documentation says it may be used.
- Elements are kept when they offer at least one action, or carry a name. Elements without an AutomationId are kept.
- Password elements keep their role and ref, but never expose a name or value. No action except `focus` may target them.
- The serialized form is one line per element, indented by depth: ref, role, name, value, states, and actions. Every untrusted string is JSON-escaped and truncated: names to 120 characters, values to 200.
- Budget: at most 400 elements. Non-interactive elements are dropped first, and every drop is reported in the observation header.

### Plan contract

The model replies with one JSON object, parsed strictly: unknown fields are rejected, and the reply is limited to 16 KiB.

```json
{"snapshot":"s3","status":"continue","actions":[{"do":"invoke","ref":"e12"}]}
```

- `status` is `continue` (one to three actions), `done` (no actions), or `give_up` (no actions).
- Actions:
  - `invoke`, `focus`, `toggle`, `expand`, `collapse`, `select`, and `scroll_into_view` take a `ref`.
  - `set_value` takes a `ref` and `text`, at most 4,096 characters.
  - `scroll` takes a `ref` and a `direction` (`up`, `down`, `left`, or `right`).
  - `key` takes `keys`: a chord such as `ctrl+l`, `enter`, or `shift+tab`, built from a fixed key vocabulary.
- Coordinates, URLs, application switching, and a risk field are not part of the contract.

### Validation

A plan is rejected, and nothing runs, unless all of the following hold:

1. It names the current snapshot.
2. Every ref exists in that snapshot.
3. The element advertises the action's capability.
4. The element is enabled.
5. A `set_value` does not target a password element.
6. The snapshot's application is on the allowlist.

### Risk and confirmation

Risk is derived locally, never asked of the model. It can only be raised:

| Action and target | Risk |
| --- | --- |
| `key` with Ctrl, Alt, or Cmd plus a letter or function key | `Destructive`, except `ctrl+l`, `ctrl+f`, `ctrl+a`, and `ctrl+z`, which are `None` |
| Copy or paste chords (`ctrl+c`, `ctrl+x`, `ctrl+v`) | `External` |
| `invoke`, `toggle`, or `select` on an element whose name matches the keyword lists (delete, remove, discard, …; pay, buy, purchase, checkout, transfer, …; send, share, publish, post, submit, …; password, sign in, log in, …) | `Destructive`, `Financial`, `External`, or `Credential` respectively |
| Anything else | `None` |

Any risk other than `None` requires user confirmation before the action runs. A declined confirmation ends the run as `refused`. The keyword lists are a heuristic over untrusted, localized names: they can add a confirmation, never remove one.

### Execution

- A batch of up to three actions runs in order.
- Before every action after the first, a fresh snapshot is taken. The action's target handle must still resolve in it, and the target must still be enabled. Otherwise the batch stops, and the remaining actions are reported as skipped (stale).
- After every action, a fresh snapshot is the evidence for that action:
  - `set_value`: the target's value equals the text (when the value is readable).
  - `toggle`, `expand`, `collapse`, `select`: the matching state changed as requested.
  - Any other action: the observation's fingerprint changed.
- A confirmed change is recorded as an `ExternalSideEffectObservation`. The backend's success return is recorded as `OsApiReturn` only.

### Outcomes

The run maps onto the four-outcome vocabulary:

- `committed`: the planner reported `done`, and the run's last executed action has an observed effect.
- `indeterminate`: the planner reported `done`, but that effect was not observed. Also: the step or action budget ran out, or the deadline passed.
- `refused`: a plan failed validation twice in a row, the observed application is not allowed, a confirmation was declined, or the planner gave up.
- `failed`: the backend or planner errored.

For `switch_app`, observe the foreground executable immediately before dispatch and again after the new snapshot. Verify only if the foreground executable changed to the requested app and the new snapshot agrees. Do not treat the backend's activation return or a snapshot of a background target as evidence. A backend without foreground observation cannot verify a switch. Sample only for switch actions rather than adding foreground queries to every observation. See [Windows backend research](../research/windows-backend.md) and [macOS desktop research](../research/macos-desktop-parity.md).

### History and diagnostics

- Each planner request carries the last 8 steps: action kind, ref, and outcome. The typed text is excluded.
- The run trace stores only kinds, risks, outcomes, and timings (`observe`, `plan`, `act`, `verify` in microseconds, plus request bytes). It never stores names, values, keys, the task text, or model output.

## Consequences

- The engine is testable on Linux with a scripted backend, and the benchmark harness measures its own overhead and the request size.
- The planner sees names and states, which closes Muesli's blindness, and refs work without AutomationIds.
- Fewer model round trips per task than Muesli, by up to the batch size. Batching costs no extra snapshots: the snapshot taken after each action is both that action's evidence and the stale check for the next action.
- Measured engine overhead is about 0.1 ms per step (`perf/baseline.json`). The request for a 300-element window is 14.9 KB, which is over the 8 KB budget and is the first hill-climb target (`docs/performance.md`).
- Task-level success is not verified. `committed` means the planner said `done` and the last action's effect was observed; it does not mean the goal was met. This is stated wherever outcomes are reported.

## Alternatives considered

- **An async runtime (tokio).** It would make it easy to overlap observation with model streaming. Rejected for v1: it adds a large dependency, raises cold start and binary size, and makes tests non-deterministic. Overlap can come later with a thread.
- **Muesli's one action per call and stop-on-any-change rule.** Rejected: [UFO2] reports fewer steps with three-action batches at equal or better success, and per-target checks keep the safety property.
- **AutomationId or name as identity.** Rejected by the UIA documentation: AutomationId is optional and only sibling-unique, and Name is not unique.
- **Model-declared risk, as in Muesli.** Rejected: an injected model controls its own declaration.
- **Confirming every click, as Muesli did for every invoke.** Rejected: [Patterns] warns of verifier fatigue. Confirmation is kept for consequential actions only.
