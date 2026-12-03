# 0021. Session switchboard from agent hooks

- Status: Accepted
- Date: 2026-12-03
- Governs:
  - the `compuse-switchboard` crate (`Signal`, `SessionState`, `from_claude_hook`, `from_codex_notify`, `classify_screen`, `Switchboard`, `Spool`, `redact`);
  - the `compuse hook` and `compuse sessions` commands.

Research: `docs/research/session-switchboard.md`.

## Context

The first layer 2 scenario (`docs/product/vision.md`) is "what needs me right now?" across many agent sessions. The answer must be exact, cost almost nothing while idle, and store nothing sensitive.

## Options (§8)

- **Conventional: watch every terminal through the accessibility tree and classify its text.**
  - Cost: an accessibility read and a classification on every change, across 15–20 windows.
  - Accuracy: a heuristic.
- **Adopted: let the agents tell us.**
  - Claude Code hooks and Codex `notify` already emit exact lifecycle events. A short-lived `compuse hook` process turns each event into one small file, and `compuse sessions` reads them.
  - There is no resident process, so idle CPU is zero.
  - Accuracy is exact for the hooked agents.
- **Shell integration marks (OSC 133).** Exact for plain commands, but not observable from outside the terminal. Deferred until we own a pseudo-terminal.
- **A resident daemon receiving events over a socket.** It would cut the per-event process start, but adds an always-on process, and a server to secure. Deferred until the measured hook cost matters.

## Decision

- **States** are `needs_approval`, `needs_input`, `failed`, `finished`, `running`, `idle` and `ended`.
  - The queue holds the first four, ordered by state in that order, then by how long the session has waited.
  - A repeated reminder (`idle_prompt`) after `finished` keeps the original waiting time.
- **Mapping.**
  - Claude Code events:
    - `Notification`: `permission_prompt` → approval; `idle_prompt`, `agent_needs_input` or an elicitation → input; `agent_completed` → finished; `auth_storage_failure` → failed.
    - `PermissionRequest` → approval, naming the tool.
    - `Stop` → finished. `StopFailure` → failed.
    - Prompt and tool events → running. `SessionStart` → idle. `SessionEnd` → removed.
  - Codex: `agent-turn-complete` → finished.
  - Unknown events change nothing.
- **What is kept:** the agent, the session id, the state, a reason of at most 160 characters, `cwd`, and a timestamp.
  - The reason comes only from Claude Code's notification `message`, the tool name, or a fixed phrase, and it is redacted.
  - Prompts, tool inputs, transcripts and assistant messages are never stored.
- **Session ids** must match `[A-Za-z0-9_-]{1,128}`. They name the spool file, so anything else is refused, which prevents path traversal.
- **Spool.** One file per session holds its latest state.
  - Files are written to a staging file and renamed, so writers never interleave.
  - An older event never overwrites a newer one.
  - Files are mode 0600 in a 0700 directory on Unix. Entries older than 7 days are pruned when the queue is read.
  - The location is `COMPUSE_HOME`, else `%LOCALAPPDATA%\compuse`, `~/Library/Application Support/compuse`, or the XDG state directory.
- **Hooks never interfere.** `compuse hook` reads at most 1 MiB, prints nothing, and always exits 0. The suggested configuration marks the hooks `async`.
- **Configuration is printed, never applied.** `compuse hook --config claude|codex` prints a snippet. The user merges it into their own settings, which is consent by construction.
- **Screen fallback.** `classify_screen` looks at the last 12 lines for approval cues, a trailing question, or an error. Its signals are `Source::Screen`, and they are ignored for 10 s after a hook signal.
- **Redaction** (`redact`) runs on every stored reason. It is a token scanner that removes:
  - vendor-prefixed keys (GitHub, GitLab, Anthropic, OpenAI, Slack, Stripe, AWS, Google);
  - JWTs;
  - values after secret-named keys (`password=`, `TOKEN:`);
  - PEM private-key blocks;
  - Luhn-valid 13–19-digit card numbers;
  - mixed-case alphanumeric tokens of 32 characters or more with entropy of at least 4.2 bits per character.

  Commit hashes, URLs, paths and compiler errors survive.

## Measurement

Release build, development container (4 cores), 200 runs:
- `compuse hook claude`: 2.51 ms p50, 2.97 ms p95. This covers process start, parse, redact, and an fsynced write.
- `compuse sessions`: 2.01 ms p50.
- Idle cost: zero, because nothing is resident.

## Consequences

- Sessions of agents without hooks appear only once a screen observer feeds `classify_screen`. That observer is future work, and will use the Windows and macOS backends.
- Codex approval requests are not reported by `notify` as far as we know (unverified). Codex sessions show only finished turns until its hooks are integrated.
- Jumping to a session's window is future work. The view already carries `cwd` and the agent, which identify the session.

## Alternatives considered

See Options. Rejected and deferred ideas are listed there so they are not re-proposed blindly.
