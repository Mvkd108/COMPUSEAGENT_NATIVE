# Session switchboard: knowing which agent session needs you

## Question

A developer runs 15–20 agent and terminal sessions. How can we tell, exactly and cheaply, which ones are waiting on approval or a question, which finished, and which failed? And how is captured text scrubbed of secrets before it is stored?

## Sources

- **[CC-hooks]** Anthropic, *Claude Code hooks reference*, https://code.claude.com/docs/en/hooks (read 2026-12-03; it names versions up to v2.1.332). These parts were read verbatim:
  - The 34 hook events. The common input fields `session_id`, `transcript_path`, `cwd`, `permission_mode` and `hook_event_name`.
  - `Notification`, with a `notification_type` from: `permission_prompt`, `idle_prompt`, `auth_success`, `auth_storage_failure`, `elicitation_dialog`, `elicitation_url_dialog`, `elicitation_complete`, `elicitation_response`, `agent_needs_input`, `agent_completed`, `quota_auto_resume_*` and `plugin_notification`.
  - `PermissionRequest`, which carries `tool_name` and `tool_input`.
  - `Stop` ("When Claude finishes responding"), which carries `last_assistant_message`.
  - `StopFailure`, and `SessionEnd` with reasons.
  - Handler options `type: "command"` and `async`. The default timeout is 600 s. SessionEnd hooks share a 1.5 s budget.
  - A hook that exits 0 with no output reports no decision. That was read verbatim for PreToolUse only. For the other events it comes from a summary, so it is unverified.
- **[Codex-config]** OpenAI, *Codex configuration*, https://learn.chatgpt.com/docs/config-file/config-advanced, reached by redirect from developers.openai.com, read 2026-12-03. It was only partly verbatim.
  - `notify = [command…]` runs a program with one JSON argument. Its `type` is currently only `agent-turn-complete`, and its fields include `thread-id`, `turn-id`, `cwd`, `input-messages` and `last-assistant-message`. These details come from a summary and are unverified.
  - `tui.notifications` accepts `approval-requested`, but whether `notify` ever receives that value is unverified.
  - Codex is licensed Apache-2.0.
- **[WT-shell]** Microsoft, *Shell integration in Windows Terminal*, https://learn.microsoft.com/en-us/windows/terminal/tutorials/shell-integration (updated 2026-12-01).
  - OSC 133 A/B/C/D marks the prompt, command start, output start, and command finished with an exit code. 0 means success; any other code is an error.
  - The page documents no way to read these marks from outside the terminal, such as through UI Automation.
- **[iTerm2]** *Proprietary escape codes*, https://iterm2.com/documentation-escape-codes.html. It gives the same FinalTerm semantics: D without B or C is ignored, and D after B alone aborts. It also defines OSC 9 notifications.
- **Semantic prompts proposal (freedesktop).** Blocked by the host's bot protection, so unverified.
- **[GH-tokens]** GitHub, *Behind GitHub's new authentication token formats*, 2021-04-05, updated 2023-05-10. It defines the `ghp_`, `gho_`, `ghu_`, `ghs_` and `ghr_` prefixes, with a CRC32 checksum in the last 6 characters. The `github_pat_` prefix is not in that post, so it is unverified and was added anyway, because over-redaction is the safe failure.
- **[AWS-ids]** AWS IAM, *Unique ID prefixes*. Access keys use `AKIA`; temporary STS keys use `ASIA`.
- **[gitleaks]** gitleaks `config/gitleaks.toml` (MIT, minVersion v8.25.0). These parts were read verbatim:
  - the `sk-ant-api03-` rule;
  - `AIza` followed by 35 characters;
  - the generic rule's keywords (access, api, auth, key, credential, creds, passwd, password, secret, token) and its entropy threshold of 3.5.
  - The Stripe, Slack, OpenAI, JWT and private-key rules were read only in summary.
- **[RFC 7468]** Textual encodings of PKIX, PKCS and CMS structures. Boundaries are `-----BEGIN label-----` and `-----END label-----`.

## Findings

1. **The agents report their own state.**
   - Claude Code's `Notification` type tells *exactly* whether a session wants permission, wants input, or finished, and `PermissionRequest` names the tool. Codex's `notify` reports finished turns.
   - That is exact and free, compared with reading 20 terminals' text through accessibility, which costs CPU on every change and is only a guess.
2. **Terminal shell integration gives exact command status, but only inside the terminal.** Windows Terminal documents no external access to marks. Using them would need our own pseudo-terminal or a shell hook. Deferred.
3. **Screen text remains the fallback** for agents without hooks. Approval prompts have recognizable cues (`(y/n)`, "Do you want to…"), but any such classifier is a heuristic and must yield to hook data.
4. **Secret shapes are well documented by prefix.** A token scanner that checks prefixes and shapes, plus Luhn for card numbers and PEM boundaries, covers the listed formats without a regex engine. A high-entropy fallback catches unknown keys.

## Adopted

- **Exact events first.** These channels are consumed: Claude Code hooks (`compuse hook claude`, run async so it never delays the agent) and Codex `notify` (`compuse hook codex`).
- **Screen classification as a labelled fallback** (`Source::Screen`). A hook signal outranks screen guesses for 10 s.
- **Minimal retention.** A hook payload is reduced on arrival to the state, a short redacted reason, and `cwd`. Prompts, tool inputs and assistant messages are never stored.

## Rejected or deferred

- **Reading all sessions through the accessibility tree as the primary channel.** It is costly and inexact where hooks exist. It stays as a fallback.
- **gitleaks rules verbatim.** Porting them would be allowed under MIT, but they need a regex engine, and half of them were read only in summary.
- **OSC 133 parsing.** There is no external access to the marks.

## Open

- Whether `idle_prompt` repeats while a session waits. The board keeps the original waiting time, so a repeat does no harm.
- Codex approval events, and Codex's own hooks payloads (https://developers.openai.com/codex/hooks), not yet read.
- Measuring false positives of the redactor and screen classifier on real session text, once live data exists.
