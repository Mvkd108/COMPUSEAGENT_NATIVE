# 0023. MCP client with a fail-closed tool gate

- Status: Accepted
- Date: 2026-12-03
- Governs: the `compuse-mcp` crate (`Client`, `Transport`, `Stdio`, `Tool`, `CallOutcome`, `ToolPolicy`, `Gate`, `Verdict`, `Approved`, `Pending`, `validate`) and the `compuse-mcp-demo-server` binary.

Research: `docs/research/mcp-client.md`.

## Context

The product acts through MCP tools as well as computer use (`docs/product/vision.md`, step 5 of the sequencing). MCP tool calls reach files, mail and services, so they fall under every rule in `AGENTS.md` §6: model output is untrusted, risky actions need confirmation, and results are data, not instructions.

## Options (§8)

- **Conventional: an MCP SDK plus a full JSON Schema validator crate, trusting tool annotations to decide what needs confirmation.**
  - Cost: a large dependency tree and an async runtime for a handful of calls. Annotations come from the server, so a hostile server could declare a delete tool read-only.
- **Adopted: a small synchronous client with a fail-closed gate.**
  - One dependency (`serde_json`). A reader thread with a channel gives timeouts on stdio without async.
  - A subset JSON Schema validator. Any keyword it does not implement makes the result `Unsupported`, which turns an automatic call into a confirmed one. It never turns a refused call into an allowed one.
  - A call can only run with an `Approved` value. Only `Gate::check` (allowed) or `Pending::confirmed_by_user` (after a human says yes) can make one. The type system enforces the confirmation rule.
- **Ask the model to judge tool risk.** Rejected: model output is untrusted (§6).
- **HTTP transport first.** Deferred: local servers (files, Git, editors) are stdio. HTTP needs OAuth 2.1 and is a separate step.

## Decision

- **Protocol.** Call `server/discover` with `_meta` (protocol version 2026-07-28, client capabilities `{}`, client info) on every request. On -32022, or any error from discover, fall back to the 2025-11-25 `initialize` handshake. Accept 2025-11-25, 2025-06-18 and 2025-03-26 there. With no overlap, fail with `NoCommonVersion`.
- **Robustness limits.** 8 MiB per message, 64 pages and 4096 tools from `tools/list`, 1024 unrelated messages per request, 200 characters of server error text, and a per-request deadline.
- **Server-initiated requests.** `ping` is answered. Everything else gets "method not found". Notifications are ignored.
- **Risk.**
  - The user can mark a tool read-only, which is the only way to run without confirmation on an untrusted server.
  - Untrusted server: every tool is destructive and open-world, whatever its annotations say.
  - Trusted server: annotations apply, with the spec defaults (`destructiveHint` true, `openWorldHint` true when absent).
  - Only a read-only tool that is not open-world runs without confirmation. Everything else needs the user.
  - Denied tools and invalid arguments are refused.
- **Results.** `CallOutcome::quoted` wraps content as untrusted data. A successful call is not evidence of an external effect (§6): the agent must still observe the effect.
- **Shutdown.** Close stdin, wait up to 2 s, then kill. The spec's SIGTERM step is skipped, because sending it needs `unsafe` or a new dependency, and the workspace forbids `unsafe` outside platform crates.
- **stderr** of the server is discarded, so server logs (which can contain user data) never reach our diagnostics.

## Consequences

- `input_required` results are reported through `CallOutcome::input_required` but not handled yet.
- The validator rejects nothing it does not understand, it only escalates. Common keywords not yet supported (`pattern`, `oneOf`, `anyOf`, `$ref`) therefore cost a confirmation, not a failure.
- Measurements (§4): none yet. Tool-call latency is dominated by the server; the client's own cost will be measured when MCP tools join the agent's action space.
