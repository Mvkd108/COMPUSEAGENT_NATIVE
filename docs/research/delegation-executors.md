# Delegation executors: handing a brief to Claude Code or Codex

## Question

How can the companion hand a `Brief` (ADR 0022) to an existing agent, so that it uses that agent's memory and tools, without the agent being able to deliver, send, pay or delete on its own?

## Sources

- **Claude Code 2.1.335 `claude --help`**, run in this container on 2026-12-03 (primary, for the installed version):
  - `-p, --print`: print the response and exit. The workspace trust dialog is skipped in non-interactive mode.
  - `--output-format`: `text`, `json` (single result), `stream-json`.
  - `--permission-mode`: `acceptEdits`, `auto`, `bypassPermissions`, `manual`, `dontAsk`, `plan`.
  - `--allowedTools`, `--disallowedTools`, `--add-dir`, `--max-budget-usd` (only with `--print`), `--no-session-persistence`, `--bare`, `--append-system-prompt`, `--restricted`, `--permission-prompts`.
- **Anthropic, "Run Claude Code programmatically"**, https://code.claude.com/docs/en/headless, read 2026-12-03 through a fetch agent:
  - The prompt is an argument after `-p`, or stdin (piped stdin capped at 10 MB).
  - Exit code 0 on success, non-zero when the run fails.
  - The `json` result carries `result`, `session_id` and `total_cost_usd`. A full field list is not given, so `is_error` and `num_turns` are **unverified**.
  - `--permission-prompts none`: anything that would prompt is denied unless a hook allows it (v2.1.259+). From v2.1.302, `-p` runs start in manual mode when nothing sets a mode.
  - `--resume <session_id>` continues a run.
  - `--bare` skips hooks, skills, MCP servers, auto memory and CLAUDE.md, and needs an API key.
- **OpenAI, "Non-interactive mode"** (Codex), https://developers.openai.com/codex/noninteractive, which redirects to https://learn.chatgpt.com/docs/non-interactive-mode, read 2026-12-03 through a fetch agent. The first 40k characters were read verbatim; the rest came from an extracted summary, marked **(summary)**:
  - `codex exec "<prompt>"`. Progress goes to stderr; only the final agent message goes to stdout. `--ephemeral` keeps no session files.
  - **(summary)** `codex exec -` reads the prompt from stdin.
  - **(summary)** `--json` prints JSON Lines events: `thread.started`, `turn.started`, `turn.completed`, `turn.failed`, `item.started`, `item.completed` (agent text in an item of type `agent_message`), and `error`.
  - **(summary)** The default sandbox is read-only. `--sandbox workspace-write` allows edits. `--full-auto` is no longer supported. `--skip-git-repo-check` lifts the Git repository requirement. `codex exec resume <SESSION_ID>` continues a run.
  - The name of the session id field in `thread.started` is **unverified**; we read `thread_id`.
  - The license of openai/codex was not checked: we use the CLI, we copy no code.

## What we adopt

- **Use the user's own agent, not a bare one.** Claude Code without `--bare` loads the user's CLAUDE.md, memory, skills and MCP servers. That is the point (`docs/product/scenarios.md`): the user's Claude already knows how they edit videos.
- **Prompt over stdin, never argv.** Command lines are visible to other processes on the machine. The brief contains redacted but private context.
- **A job folder per delegation.** The process runs with that folder as its working directory. Claude Code: `--permission-mode acceptEdits` (edits are limited to the working directory and added directories) plus `--permission-prompts none`, so anything that would need approval is denied, not asked. Codex: `--sandbox workspace-write`.
- **Draft, never deliver.** The prompt says so, and the permission setup enforces as much of it as the agents allow. Delivery to the counterpart is a separate step that the user confirms (`AGENTS.md` §6).
- **The executor's final message is untrusted data.** It is quoted, not followed.
- **Executor success is not item completion.** The item stays delegated until the observer sees evidence, for example the file sent back in the thread.

## Open

- A user's permission allow rules or hooks can still allow outward MCP tools in a Claude Code run. We cannot list every outward tool. Measured mitigation needs live testing.
- `--max-budget-usd` caps cost for Claude Code. Codex has no documented equivalent in the part we read.
- Verify the exact `json` result fields of Claude Code and the Codex `thread.started` fields on a live run.
