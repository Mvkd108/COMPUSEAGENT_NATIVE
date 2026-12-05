# Performance

Rule: `AGENTS.md` §4. Decision: `docs/adr/0004-performance-hill-climbing.md`.

The budgets below are **targets**. Measured numbers live in `perf/baseline.json`, produced by `crates/compuse-bench`. Every hot-path change reports its before-and-after numbers from that harness.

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

## Harness and baseline

```bash
cargo run --release -p compuse-bench                           # print to stdout
cargo run --release -p compuse-bench -- --write perf/baseline.json
```

The harness runs the engine (`crates/compuse-agent`) against a synthetic window of 300 elements, with a backend and planner that respond instantly. It therefore measures our own overhead and our request size. It does **not** measure accessibility API calls, input injection, or model latency. Those need a real desktop and a model provider, and their harness arrives with the platform backends.

Each metric runs 5 rounds of 2,000 iterations, after 200 warm-up iterations per round. The file reports median p50, p95, and p99 across rounds, plus the p50 spread between rounds.

**Noise (measured 2026-12-02 on a 4-CPU Linux x86_64 cloud container):**

- p50 medians differed by up to about 1.5× between separate processes, while the spread within one process was often 1.01–1.03×.
- Compare a change only against the median of at least three separate runs on the same machine.
- Treat differences under about 1.6× as noise on this kind of machine. Use a dedicated machine for finer comparisons.

**Baseline (2026-12-02, same container, one run; see the noise note above):**

| Metric | Value | Budget | Status |
| --- | --- | --- | --- |
| `model_bytes_per_step` (300-element window) | 14,864 B | p50 ≤ 8 KB | **Over budget** with the full tree; 4,949 B with `--select-elements` (ADR 0039, 2026-12-05) |
| observation bytes within that request | 13,760 B | — | 258 of 300 elements kept, 42 dropped (unnamed, non-interactive) |
| snapshot build (p50) | 32 µs | part of `observe_ms` ≤ 40 ms | Engine share only. The accessibility API call that dominates `observe_ms` is not measured here |
| request build (p50) | 38 µs | — | — |
| plan parse, 3 actions (p50) | 4 µs | — | — |
| two-step engine run, instant backend and planner (p50) | 193 µs | — | About 0.1 ms per step of engine overhead, against roughly 10 s per model call reported by UFO2 |

## Measured `observe_ms` on Linux (AT-SPI)

`gtk3-widget-factory` (GTK 3.24.41) on Xvfb, release build, 4 vCPUs, 20 runs of `compuse snapshot --backend atspi --app gtk3-widget-factory`: p50 17.2 ms, p95 23.0 ms, max 24.0 ms, for 261 nodes walked and 105 elements kept (ADR 0041). The sequential walk it replaced took about 145 ms.

## Measuring `observe_ms` on Windows

`cargo run --release -p compuse-windows --example snapshot -- 3 20` takes 20 snapshots of the window focused within 3 seconds. It reports the p50, p95, and max of `observe_ms`, which covers UIA access, value reads, and the in-process walk, together with element and byte counts. There are no Windows measurements yet. When there are, record them per application (for example `notepad.exe`, `explorer.exe`, a Chromium browser) with the machine described, as for `perf/baseline.json`.

## Model tokens

Every `StepTrace` records the provider's `TokenUsage`: input, output, cache read, and cache creation. Prompt caching is off because the only stable prefix (`PLANNER_CONTRACT`, about 300 tokens by estimate) is below Opus 5.5's 512-token minimum (`docs/research/anthropic-planner.md`). `crates/compuse-anthropic/examples/plan_once.rs` sends the same request twice; a `cache_read` of 0 on the second request confirms the estimate. There are no live token numbers yet, because live calls need the owner's credentials.

## First hill-climb target: request size

At 14.9 KB per step for a 300-element window, request size is the metric furthest over budget. Candidate levers, none applied yet:

- Leave out actions that are a role's default (a button's `invoke`, a checkbox's `toggle`).
- Send skeleton snapshots with expansion on request.
- Send only the elements that changed since the previous step.
- Drop indentation.

Each of these changes what the model reads, so each can lower `success_rate`. This harness cannot measure `success_rate`. A change to the observation format waits for the live-model evaluation suite, and must not lower success there.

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
