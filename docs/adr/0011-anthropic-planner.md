# 0011. Anthropic planner over raw HTTP

- Status: Accepted
- Date: 2026-12-03
- Governs: `crates/compuse-anthropic`; the `Planner` interface in `crates/compuse-agent`
- Research: `docs/research/anthropic-planner.md`

## Context

The engine needs a real `Planner`. Claude is the default provider. There is no official Rust SDK, and the engine is synchronous (ADR 0009).

## Decision

1. **Planner interface changes in `compuse-agent`:**
   - `PlannerRequest` carries `system` (the fixed contract) separately from `text`.
   - `Planner::plan` returns a `PlannerReply` with `text` and an optional `TokenUsage`, which the step trace records.
   - `PlannerError` gains `Rejected` (the provider refused the request) and `Truncated` (the reply was cut off by the token limit).
2. **`AnthropicPlanner`** posts to `/v1/messages` with `ureq` 3.5.2, using:
   - `anthropic-version: 2026-10-21`;
   - an API key (`x-api-key`) or OAuth token (`Authorization: Bearer`), from `ANTHROPIC_API_KEY` or `ANTHROPIC_AUTH_TOKEN` in that order;
   - model `claude-opus-5-5`, effort `medium`, `max_tokens` 16,000, and no `thinking` field;
   - `output_config.format` set to the plan JSON schema;
   - `fallbacks: "default"` and the beta header, only for models documented to support them.
3. **No prompt caching** until a measurement shows a stable prefix of at least 512 tokens.
4. **Retries and timeouts.** A 120 s timeout per attempt, and 2 retries on 408, 429, 500, 502, 503, 504, and 529, timeouts, and connection errors, honoring `retry-after` with a 20 s cap. Other statuses map to `Rejected` without retrying.
5. **Redaction.** Credentials never appear in `Debug` output. Provider error bodies and reply text never reach diagnostics.
6. **Untrusted replies.** The plan schema is a convenience. The engine's `parse_plan` remains the authority.

## Consequences

- One small dependency, `ureq` (with `rustls`), and no runtime.
- Tests run against a local mock HTTP server, with no network and no credentials.
- Live calls are not exercised in CI.

## Alternatives considered

- **`reqwest` blocking.** Rejected: it pulls in tokio, conflicting with ADR 0009.
- **Tool use with `strict: true` instead of JSON output.** Rejected: Opus 5.5 rejects forced `tool_choice`, so a call is not guaranteed, while `output_config.format` constrains every reply.
- **Caching the contract.** Rejected for now: it is below the minimum cacheable size.
- **Multi-turn history in `messages`.** Deferred: it would make the prefix cacheable, but the engine deliberately sends a compact summary of history. The choice waits for cost and latency measurements.
