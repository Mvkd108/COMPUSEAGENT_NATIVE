# Fireworks planning latency

## Question

Can a longer stable prefix or streamed responses materially reduce cold Windows planning time while preserving validation, confirmation, and observed completion? The previous five-task profile attributed 73% of mean cold wall time to planning. The conventional path sends a stable system message, then task, optional tools, history, and the latest observation; it waits for a complete provider reply and validates the whole plan against the current snapshot before acting.

## Sources

- Fireworks AI, [Prompt Caching](https://docs.fireworks.ai/guides/prompt-caching) and [Chat Completions](https://docs.fireworks.ai/api-reference/post-chatcompletions), live API documentation accessed December 2026. Caching matches exact prefixes and session affinity can improve routing. The API exposes cached token counts through usage or response headers, server TTFT in seconds, and incremental content with terminal metadata for streaming. None of this guarantees a cache hit or a speedup on Qwen4-Max.
- Lianmin Zheng et al., [SGLang: Efficient Execution of Structured Language Model Programs](https://arxiv.org/html/2312.07104v2), arXiv v2 (2024), §3 and Appendix A. RadixAttention reuses KV state across shared prefixes. A stable prefix can avoid repeated prompt computation; adding instructions just to lengthen it may cost more than it saves and changes the control prompt.
- Yaniv Leviathan, Matan Kalman, and Yossi Matias, [Fast Inference from Transformers via Speculative Decoding](https://proceedings.mlr.press/v202/leviathan23a.html), ICML (2023). The draft is checked by the authoritative model before acceptance; the analogy here is to speculate on computation, not on an irreversible side effect.

## Candidates and safety decisions

1. **Stable-prefix cache routing.** Rank first because it changes no execution gate. Keep system first, move a registered tool catalog ahead of the task if present, leave the observation last, and route same-task calls with a fresh per-run affinity key. The five-task suite has no MCP catalog, so its effective prompt order was identical to the control. This measures cache-aware routing for an already stable prefix, not the performance effect of reordering a populated tool catalog.
2. **Streamed planner responses.** Rank second. Measure SSE timings and complete response latency before changing the execution contract. The probe buffered the stream through terminal status and passed the full reply to the unchanged Rust parser. An action object can close before later tokens invalidate the plan (invalid envelope, excessive actions, malformed tail, refusal, or truncation). The current plan format cannot execute early and still preserve the whole-plan gate. The safe design to evaluate next, if justified, is a separately framed, terminal, locally validated first-action plan; later proposals must bind to a fresh snapshot and pass all existing gates. That protocol was not implemented or measured. Time to first content is not time to first executable action.
3. **Overlap verification and planning.** Rank third. In `Engine::execute_batch`, the post-action observation supplies the next snapshot and the verification outcome becomes part of planning history. Starting the real request before both are known would change its input. A speculative request would have to be discarded on any difference in snapshot, evidence-dependent history, cancellation, or terminal routing. More than one call can be needed per step, and waiting for the authoritative state may leave little work to overlap. No overlap prototype or savings claim.

## Trial

Use the five tasks in `perf/waa-windows-apps.json` via `scripts/waa_runner.py`, the same release control binary for all arms, and Fireworks Qwen4-Max. Route all arms through the same loopback probe for telemetry; it requests provider timing metrics and records counts and times only. Cold runs start with a fresh recipe file; Pass 2 shares the file to test replay. Reset synthetic Notepad text before each two-pass run; other app state is not fully reset. Metrics and limitations are in the [experiment log](../experiments/windows-12h-log.md).
