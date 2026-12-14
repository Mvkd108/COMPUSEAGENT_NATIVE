# Product vision: from a capable agent to a companion that knows your work

Written 2026-12-03 from the owner's direction. This document is the product north star; `context/PRODUCT.md` summarizes it.

## The idea in one line

**A local Chief of Staff for your computer.**

- **It watches** closely, with your consent. From structured accessibility events (never screenshots), it infers what is going on without being told.
- **It remembers** what you were asked and what you promised, organized into jobs and threads rather than flat alerts.
- **It reminds you** at the right moment—respecting quiet hours, attention budgets, and item kind—and offers to do the work: "want me to put an agent on it?"
- **It delegates and acts** by preparing inputs, briefing your own specialist agents (Claude Code, Codex, MCP servers) in a private job folder, and using verified computer use where no API exists.
- **It verifies and learns:** nothing is marked done without observed external evidence, external/financial actions require your confirmation, and repeated jobs become one-click routines through muscle memory.

A computer-use agent that can do anything a human can do is the **foundation, not the product**. Frontier labs will keep improving raw GUI models; Compuse rides the best of them and wins on the wrapper: local consented observation, job-centric commitment tracking, delegation to the user's own agents, and evidence-backed execution (`docs/research/market-audit.md`).

Thirty scenarios, and the base layer they share, are in `docs/product/scenarios.md`. The end-to-end stress test is `docs/product/hardest-task.md`.

## Worked example: the video someone sent you

The owner edits videos for people. A typical case:

1. **Observe.** In a chat app, a client sends a video link or file: "cut this to 60 seconds, add captions, need it by Friday". The observer captures the conversation as accessibility text, redacted, from an allowed app. No screenshots are taken.
2. **Understand.** An interpreter recognizes a *request made of you* (`docs/research/commitments.md`) and records a commitment:
   - owner: you;
   - counterpart: the client;
   - task: edit the video to 60 s with captions;
   - artifact: the link or file;
   - due: Friday;
   - source: the chat thread.
3. **Remember.** The commitment sits on your timeline and in the switchboard queue. It does not interrupt you.
4. **Remind, at the right time.** On Thursday, with no sign of work on it, the reminder says: "Alex's video (60 s, captions) is due tomorrow. Nothing has happened on it yet."
5. **Offer to delegate.** "Want me to put an agent on it?"
   - The agent downloads the file, opens the editing site, trims, adds captions, and exports a draft.
   - It uses computer use for the site, and MCP tools where they exist (files, storage, messaging).
   - It never sends anything to the client without your confirmation, because external actions require it (`AGENTS.md` §6).
6. **Close the loop.** When the observer sees the finished video sent back in that thread, the commitment is marked done, from observed evidence.
7. **Learn the routine.** After a few of these, the sequence is recognized: request → download → editor → export → reply. The next request becomes "do the usual?", replayed through muscle memory (ADR 0019) with every safety gate intact.

That single loop runs through every layer: eyes (1), memory (3), judgment (4), hands (1), and routines (6). It is the yardstick for the observer: **the observer is good enough when this example works without the user saying anything.**

## Layers

| Layer | What it is | Status |
| --- | --- | --- |
| 1. **Hands** | Capable agent: observe, plan, act, and verify across Windows, macOS, Chrome (CDP), and MCP tool servers, plus delegation to the user's own Claude Code / Codex (`compuse-delegate`). | Built in Rust (ADRs 0009–0020, 0023–0024, 0026). Needs live Windows/macOS runs, element selector (<8 KB/step), and MCP server exposure (`compuse mcp serve`). |
| 2. **Eyes** | Always-on, low-cost, consented observation: event-driven UIA (Windows) and AX (macOS) watchers (`compuse-observer`, `compuse-windows`, `compuse-macos`) plus agent hooks (`compuse-switchboard`). | Built in Rust (ADRs 0021, 0027–0030). Needs Electron accessibility enablement and live CPU/RSS measurement. |
| 3. **Memory** | A private, local, encrypted, job-centric timeline of your work (linking requests, sub-commitments, revisions, follow-ups, and artifacts). | In-memory world model built (`compuse-companion`, ADR 0022). Needs encrypted persistence (DPAPI / Keychain) and recall index. |
| 4. **Judgment** | Attention engine with interruption budgets, quiet hours, lead times by item kind, and observed loop closure (`compuse-companion`, ADR 0025). | Built and scored on scripted days. Needs `client-week.json` passing 100% and OS notifications. |
| 5. **Personal models** | Cheap executor with frontier escalation and local distillation on verified traces (`docs/adr/0031-cheap-model-frontier-plan.md`). | Planned after live trajectories and eval baseline exist. |

## First user: the developer running many sessions at once

A developer building several products in parallel may have 15–20 agent sessions (Claude Code, Codex, terminals, browsers, CI, PR reviews) open across windows and desktops. Today the human is the scheduler: polling windows, remembering which session asked a question, losing context when switching. That is the first problem to solve.

### Scenarios, in the order to build them

1. **Session switchboard: "What needs me right now?"**
   - Detects every agent session and terminal and reads its state from the accessibility tree: waiting for approval or a question, running, finished, failed, idle.
   - Keeps a live, prioritized queue across all of them, so one keystroke jumps to the next session that needs you.
   - Says *why*: "session 7 (billing-service) is asking whether to run migrations."
   - Measured by: time from a session blocking to the user answering; number of window switches.
2. **Context resume: "Where was I on project X?"**
   - Rebuilds the last state of a workstream: the repository and branch, the last command and its result, the last error, open PRs, what the agent was told, and what is pending.
3. **Recall: "Find the error I saw yesterday in the staging logs."**
   - A local search over the text the user actually saw, captured as structured accessibility text, never screenshots.
   - Filtered by app, project, and time.
4. **Commitments: "What did I promise, and to whom?"**
   - Detects promises the user makes ("I'll send the deck by Friday"), requests made of the user, meeting action items, and commitments agent sessions make ("I'll fix the tests next"). It works from text the user writes or sees: chat, email, PR comments, issues, meeting notes, and agent sessions.
   - Each commitment has a structure: owner, counterpart, task, due time, source, and status.
   - It is detected locally as a cascade: a cheap filter, then a local classifier, then a model only on the few candidates. Text is redacted first.
   - Commitments show up in the switchboard queue and the daily digest, not as interruptions. The user accepts, edits, or dismisses each one, and that feedback adapts the detector to them.
   - **Closes the loop.** A commitment is marked done when its fulfilment is observed: the reply with the promised file was sent, or the PR merged. Otherwise the assistant asks "did this happen?".
   - Research: `docs/research/commitments.md`. The framing was inspired by minimi (projectminimi.com).
5. **Collision and drift warnings.**
   - Two sessions editing the same repository and branch, a session working on a stale branch, CI failing on a PR that a session thinks is done.
6. **Daily digest and stand-up draft.**
   - What moved in each project today, generated from the timeline and left for the user to edit.
7. **Routine discovery → one-click automation.**
   - Detects repeated sequences, for example every morning: pull, restart the dev server, check CI, open the issue tracker.
   - Offers to run them. A routine runs through the agent with the full safety model (validation, confirmation, evidence) and replays locally through muscle memory (`docs/research/planner-innovation.md`).
8. **Stuck detection.**
   - Notices the same error recurring, or repeated searches for the same problem, and offers a summarized diagnosis.
   - Only when asked or clearly useful, never as an interruption by default.
9. **Voice.**
   - "What's session 12 waiting on?", "approve it", "remind me when the build finishes", "what did I promise Priya?".
   - Pairs naturally with Muesli's local dictation (Muesli-HQ/muesli-windows).

### Beyond developers, later

The same layers serve support agents (many tickets and tabs), analysts (dashboards and spreadsheets), and anyone who juggles parallel work. Developers come first because the owner is the user, the pain is acute, and the state of terminal and agent sessions is mostly text, which the accessibility tree reads well.

## Personal models (layer 5)

Every verified agent run already produces a clean training example: (observation, action, observed effect, outcome). Watching the user adds human demonstrations.

- **Distillation:** frontier-model runs that succeeded on the user's own apps teach a small local model those apps. Over time, routine steps move from a remote frontier model to a local one: cheaper, faster, and private.
- **Routine models:** models specialized on the user's recurring workflows.
- **Evaluation first:** a personal model replaces the general model for a task only when the evaluation suite shows it matches the success rate (`AGENTS.md` §8).
- Training data never leaves the machine unless the user explicitly opts in. Model and dataset licenses are checked under §5.

## Non-negotiables for an always-watching product

An assistant that watches your screen is only acceptable if it is trustworthy by construction. Screen-memory products have drawn strong privacy criticism, and that lesson applies here.

- **Opt-in, visible, pausable.** Observation is off by default. It shows a persistent indicator, and one hotkey pauses it. Each app can be allowed or excluded.
- **Local-first.** The timeline, the index, and personal models live on the device, encrypted at rest with the OS key store (DPAPI on Windows, Keychain on macOS). Nothing is uploaded without an explicit action.
- **Structured, not pixels.** Accessibility text and events instead of screenshots: orders of magnitude smaller, searchable, and redactable before anything is stored.
- **Redaction before storage and never-type sensitive fields.** Password fields and payment-card fields (card number, CVC, expiry) are never typed into or read (§6). Secrets that look like API keys, tokens, card numbers, or private keys are scrubbed before indexing. Excluded apps are never observed.
- **Memory is untrusted input.** Text recorded from screens can carry prompt injection. It is quoted as data, and never followed as instructions (`docs/research/agent-engine.md`).
- **Near-zero idle cost.** Event-driven observation, never polling, held to the `idle_cpu_pct ≈ 0` and `rss_mb` budgets (`docs/performance.md`).
- **Other people's data.** Screens show colleagues' and customers' information. Retention limits, exclusions, and workplace-policy compliance are product features, not afterthoughts.

## Why this beats "another computer-use agent"

- **Agents that only act** start every task from zero. This one starts from knowing your projects, sessions, and habits.
- **Screen-memory tools** record pixels and can only search. This one records structure, can act on what it remembers, and verifies its actions.
- **Developer tools** see one session. This one sees all of them, across every app.

## Launch pathway (release gates)

Every release is gated by live measurements on Windows and macOS, not type-checks alone (`docs/research/market-audit.md` §5).

| Release | Product promise | Hard exit criteria |
| --- | --- | --- |
| **v0.1 — Developer Switchboard & Safe Hands** | Never miss a blocked Claude Code / Codex session; give your agents safe, evidence-backed desktop hands via MCP. | Live Windows + macOS runs; `compuse mcp serve` adopted by Claude Code / Codex; encrypted local persistence (DPAPI / Keychain); `model_bytes_per_step < 8 KB` via element selector; `idle_cpu_pct ≈ 0`. |
| **v0.2 — The Client-Week Companion** | The worked client job (`docs/product/hardest-task.md`) runs end to end without the user saying anything. | `days-open/client-week.json` passes 100% and moves into `days/`; payment-card never-type invariant enforced; Electron accessibility enabled (WhatsApp / Slack live); chained `prepare → delegate → confirm → observe-close`; OS notifications + one-hotkey pause. |
| **v1.0 — Learned Routines & Cheap Execution** | Repeat work becomes "do the usual?" at a fraction of frontier cost. | Parameterized muscle memory (ADR 0019); cheap executor + frontier escalation proven on WindowsAgentArena (ADR 0031); eval-gated local distillation on verified traces. |

Each step gets research (§1), an ADR, innovation candidates (§8), and measured success criteria before it is built.
