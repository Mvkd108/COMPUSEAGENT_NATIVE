# Performance

Rule: `AGENTS.md` §4. Decision: `docs/adr/0004-performance-hill-climbing.md`.

There is no runnable agent path yet, so there are no measurements. The budgets below are **targets**. The first runtime module ships a benchmark harness and commits a measured baseline to `perf/baseline.json`. From then on, every hot-path change reports its before-and-after numbers against that baseline.

## Metrics

| Metric | Definition | Target budget |
| --- | --- | --- |
| `observe_ms` | Request for a snapshot → structured observation ready, for the focused window | p50 ≤ 40 ms, p95 ≤ 120 ms |
| `plan_ms` | Observation sent → first actionable token parsed from the model | Model-bound; tracked, minimized by sending fewer and smaller requests |
| `act_ms` | Validated action → OS call returned | p95 ≤ 30 ms |
| `verify_ms` | Action returned → expected state observed or refuted | p95 ≤ 150 ms |
| `step_ms` | `observe` + `plan` + `act` + `verify` for one step | Tracked per task suite |
| `task_ms` | User command → final outcome | Tracked per task suite |
| `ttfa_ms` | User command → first action executed | ≤ 1.5 s on the reference suite |
| `model_bytes_per_step` | Request bytes sent to the model in one step | p50 ≤ 8 KB |
| `model_tokens_per_step` | Input and output tokens in one step | Tracked, with cache-hit ratio |
| `model_calls_per_task` | Model round trips per task | Minimize |
| `ipc_bytes_per_step` | Bytes between the agent and the platform backend | p50 ≤ 16 KB |
| `cold_start_ms` | Process start → ready to accept a command | ≤ 50 ms |
| `idle_cpu_pct` | CPU while idle in the background | ≈ 0 |
| `rss_mb` | Resident memory while idle | ≤ 30 MB |
| `success_rate` | Tasks completed correctly on the reference suite | Must not regress |

Speed never comes at the cost of `success_rate`. A faster change that lowers success is a regression.

## Measurement

- Same machine, same build configuration, warm caches unless the metric is a cold metric. Report p50, p95, and the number of runs.
- Model metrics are measured against a recorded-replay model stub, so planner variance does not hide local regressions. They are also measured against the live model on the reference suite.
- Results are written as JSON next to the commit hash. Only measured numbers are recorded.

## Hill-climbing loop

1. Pick the metric that is furthest over its budget.
2. Profile it and form one hypothesis.
3. Change one thing, then measure.
4. Keep the change only if the target metric improves and nothing else regresses, `success_rate` included.
5. Repeat.

## Known levers (from `docs/research/open-source-computer-use.md`)

These are hypotheses to measure, not results:

- **Accessibility tree first, screenshots second.** A compact text snapshot is far smaller than an image, both in bytes and in model tokens.
- **Stable element refs.** The model answers with a short ref, such as `@e12`, and the backend resolves it locally. No coordinates or descriptions travel back.
- **Skeleton and diff snapshots.** Send a depth-limited tree first and expand only the subtrees the model asks for. After an action, send only what changed.
- **Batched accessibility reads.** UI Automation cache requests on Windows and batched attribute reads through AX on macOS remove cross-process round trips per property.
- **Persistent daemon.** Keep the accessibility connections and the model connection warm, and avoid paying process startup per command.
- **Fewer model round trips.** Use short multi-action plans with local verification of each step, and call the model again only when verification fails or the screen changes unexpectedly.
- **Overlap work.** Start the next observation while the model is still streaming its answer.
- **Prompt caching.** Keep the system prompt and tool schema byte-stable, so the provider's prompt cache hits.
- **Direct commands before GUI.** When an application offers a command-line, scripting, or browser-protocol route, use it, and fall back to GUI actions only where it does not (UFO² hybrid actions).
