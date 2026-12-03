# Anthropic planner: calling Claude from the engine

Researched 2026-12-03 for `crates/compuse-anthropic` (`docs/adr/0011-anthropic-planner.md`), under `AGENTS.md` §1.

## Questions

1. Which model, API version, and request shape should the planner use, given that no official Rust SDK exists?
2. How can the reply be guaranteed to be one JSON object matching the plan contract?
3. Does prompt caching help this workload?
4. How should errors, refusals, retries, and timeouts be handled?
5. Which HTTP client fits a synchronous engine?

## Sources

| Ref | Source |
| --- | --- |
| [API-skill] | Anthropic. Claude API reference bundled with Claude Code (skill `claude-api`, version 2.1.335): the main guide, `curl/examples.md`, `shared/prompt-caching.md`, `shared/error-codes.md`, `shared/tool-use-concepts.md` (Structured Outputs), and `shared/model-migration.md` (fallbacks). Read 2026-12-03. Model table cached 2026-11-03. |
| [ureq] | `ureq` 3.5.2 crate source: `lib.rs` (timeouts), `config.rs`, `proxy.rs`, `error.rs`, `Cargo.toml` features. Read 2026-12-03. https://crates.io/crates/ureq/3.5.2 |

## Findings

1. **Request shape.** [API-skill]:
   - Languages without an official SDK use raw HTTP to `POST https://api.anthropic.com/v1/messages`.
   - Required headers: `content-type: application/json`, `anthropic-version: 2026-10-21`, and `x-api-key`. An OAuth token goes in `Authorization: Bearer` instead.
   - Default model `claude-opus-5-5`. Its thinking is always on: omitting `thinking` runs adaptive, and `disabled` is a 400. Effort defaults to `medium` and should be set explicitly.
   - Assistant prefill is a 400. Non-streaming requests should default to `max_tokens` around 16,000.
2. **Structured output.** [API-skill]: `output_config: {format: {type: "json_schema", schema}}` constrains the response to the schema.
   - Supported: `enum`, `const`, and `anyOf`.
   - Not supported: numerical, string-length, and complex array constraints.
   - `additionalProperties: false` is required on every object.
   - New schemas compile once and are then cached for 24 hours.
   - With `stop_reason` of `refusal` or `max_tokens`, the output may not match the schema.
3. **Caching.** [API-skill]: the minimum cacheable prefix on Opus 5.5 is 512 tokens, and shorter prefixes silently do not cache. The planner's fixed system text (`PLANNER_CONTRACT`) is about 1.1 KB, an estimated ~300 tokens. Everything else changes every step. An automatic top-level breakpoint lands after the unique tail, which makes it "a pure surcharge". `usage.cache_read_input_tokens` and `cache_creation_input_tokens` are the only ground truth.
4. **Errors.** [API-skill]:
   - Statuses 400, 401, 402, 403, 404, 409, and 413 are request or credential problems.
   - 429, 500, 504, and 529 are worth retrying, honoring `retry-after`. The official SDKs retry twice by default.
   - Code must branch on the status, `error.type`, or `error.details.error_code`, never on message text.
   - `stop_reason: "refusal"` arrives with HTTP 200. On Opus 5.5 the guide recommends `fallbacks: "default"`, with beta header `server-side-fallback-2026-07-01`, which re-runs a declined request on a fallback model inside the same call. This is supported on Fable 5.2 and 5.1, Opus 5.5 and 5, and Sonnet 5.5. Haiku 5.5 has no server-side fallback.
5. **HTTP client.** [ureq]:
   - Blocking I/O, `forbid(unsafe)`, and rustls with bundled roots by default.
   - Its `Agent` pools connections.
   - `timeout_global` bounds the whole exchange, including reading the body.
   - `http_status_as_error(false)` lets the caller read error bodies.
   - The proxy defaults to `Proxy::try_from_env()`, which also honors `NO_PROXY`.
   - Error variants include `Timeout` and `Io`.

## Adopted

- A raw HTTP client on `ureq`, with no async runtime (ADR 0009). The `system` field carries `PLANNER_CONTRACT`, and a single user message carries the task, history, and observation.
- Model `claude-opus-5-5` and effort `medium` by default, both configurable. `thinking` is omitted. `max_tokens` is 16,000.
- `output_config.format` with a plan schema mirroring the engine's contract. The engine's strict parser still validates every reply (ADR 0009): the schema reduces rejections, but it is not trusted.
- `fallbacks: "default"` with the beta header, sent only for the models listed as supporting it.
- **No `cache_control` for now.** The only stable prefix is below the cacheable minimum. Each step's token usage, including the two cache fields, is recorded in the step trace, so a live run can confirm this or show otherwise.
- Up to 2 retries on 408, 429, 500, 502, 503, 504, and 529, timeouts, and connection errors. Waits honor `retry-after`, are capped at 20 s, and otherwise back off exponentially from 0.5 s.
- `refusal` → `PlannerError::Refused`. `max_tokens` → `Truncated`. Other 4xx → `Rejected`, with no retry. Error bodies are never surfaced, because they can echo request content.

## Open

- Live verification needs a credential and costs money, so it waits for the owner. Run `examples/plan_once.rs`.
- Whether the JSON schema measurably lowers plan rejections and raises `success_rate` needs the live evaluation suite.
- Whether a multi-turn conversation, which grows a cacheable prefix, beats single-turn requests on latency and cost per completed task needs to be measured.
