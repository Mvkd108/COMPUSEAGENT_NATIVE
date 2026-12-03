# MCP client: giving the agent MCP tools

## Question

What must a client implement so that our agent can call tools on MCP servers safely? And what does the current specification require?

## Source

Model Context Protocol specification **2026-07-28**, the latest at https://modelcontextprotocol.io/specification/latest, read 2026-12-03. Pages read:
- basic, versioning, transports, stdio, streamable-http, tools, authorization;
- the 2025-11-25 lifecycle page, for older servers.

Second pass, 2026-12-03, through a fetch agent: https://modelcontextprotocol.io/specification/2026-07-28/schema (paged), `/basic`, `/basic/lifecycle` (titled "Versioning and Compatibility"), `/server/tools`, and `/server/discover`. The schema page is large; the Tool, ToolAnnotations and ListToolsResult wording below came from extracted summaries of it, not verbatim reads, and is marked **(summary, unverified verbatim)**.

Not read: the security best-practices page.

## What it says

- **Stateless JSON-RPC 2.0.** There is no `initialize` handshake in 2026-07-28. Every request carries `_meta` with:
  - `io.modelcontextprotocol/protocolVersion` (required);
  - `clientCapabilities` (required);
  - `clientInfo` (recommended).
- Servers MUST implement `server/discover`. An unsupported version gets error -32022, which lists the versions the server supports.
- Clients fall back to the 2025-11-25 `initialize` → `notifications/initialized` sequence for older servers.
- Results carry `resultType` (`complete` or `input_required`). An absent value means `complete`.
- **stdio.** One JSON message per line, with no embedded newlines. The server's stdout carries only MCP messages; stderr is for logs and is not an error signal. Shutdown: close stdin, wait, then SIGTERM, then SIGKILL.
- **Streamable HTTP.** A single endpoint. Every message is a POST, answered as JSON or as a request-scoped SSE stream. The `MCP-Protocol-Version` header is required.
  - There are no sessions or GET streams in 2026-07-28.
  - Servers MUST validate `Origin`, and SHOULD bind to localhost when local.
- **Tools.**
  - `tools/list` is paginated with a cursor.
  - `tools/call` takes `name` and `arguments`, and returns `content` blocks (text, image, audio, resource_link, resource), `isError`, and optional `structuredContent` that is validated against `outputSchema`.
  - Execution errors come back as `isError` so the model can self-correct.
- **Trust.** "Clients MUST consider tool annotations to be untrusted unless they come from trusted servers." Hosts "must obtain explicit user consent before invoking any tool". There "SHOULD always be a human in the loop". Clients SHOULD show tool inputs before calling and SHOULD validate results before giving them to the model.
- **Authorization (HTTP).** OAuth 2.1, RFC 9728 protected-resource metadata, and the RFC 8707 `resource` parameter. Tokens are never put in URLs. stdio servers take credentials from the environment.

## Schema details (second pass)

- **`server/discover`.** Request params carry only `_meta`. Result: `resultType`, `supportedVersions: string[]`, `capabilities`, optional `instructions`, `ttlMs`, `cacheScope` (`public` or `private`). Server identity is in `_meta["io.modelcontextprotocol/serverInfo"]` (`name`, `version`), not a top-level field. Servers MUST implement it; clients MAY call it.
- **`_meta` keys:** `io.modelcontextprotocol/protocolVersion` (required), `io.modelcontextprotocol/clientCapabilities` (required, `{}` means none), `io.modelcontextprotocol/clientInfo` (SHOULD be on every request). A missing required key gets -32602.
- **Unsupported version:** error -32022, `data: { supported: string[], requested: string }`. The client SHOULD pick a mutually supported version and retry.
- **Tool** **(summary, unverified verbatim)**: `name` (1–128 chars of `A-Za-z0-9_-.`), optional `title`, `description`, `icons`, required `inputSchema`, optional `outputSchema`, optional `annotations`.
- **ToolAnnotations defaults** **(summary, unverified verbatim)**: `readOnlyHint` false, `destructiveHint` true, `idempotentHint` false, `openWorldHint` true. So a tool with no annotations must be treated as destructive and open-world.
- **Schemas.** No `$schema` means JSON Schema 2020-12. `inputSchema` root MUST be `type: "object"`. `$ref` to network URIs must not be dereferenced automatically.
- **`tools/list`:** params `cursor`; result `tools`, `nextCursor`, `ttlMs`, `cacheScope`.
- **`tools/call`:** params `name`, `arguments`, optional `inputResponses`, `requestState`. Result `resultType` (absent means `complete`; also `input_required`), `content`, `structuredContent`, `isError` (absent means false).

## Fit with our invariants (`AGENTS.md` §6)

- **MCP tools become actions** in the plan contract. Each is validated locally against the tool's `inputSchema` before it is called.
- **Risk is derived by us, not from annotations.** We use our own policy: a per-server and per-tool allowlist, kept read-only by default. Write tools are confirmed the first time and per call unless the user allows them, and external or financial ones always are. `readOnlyHint` and `destructiveHint` are untrusted, so they can only *raise* risk, never lower it.
- **Results are untrusted data**, quoted to the model like screen text. That is prompt-injection hygiene.
- **Outcome evidence.** A successful `tools/call` is not proof (§6). `committed` still needs an observed effect, read back through a read tool or the screen.

## Open

- Confirm the ToolAnnotations wording verbatim against the raw schema.
- `input_required` results (server asks the user for input mid-call) are not handled yet; the client reports them as needing the user.
- Choose the first servers to support. The candidates are filesystem, GitHub, mail and calendar.
