# Product vision: from a capable agent to a companion that knows your work

Written 2026-12-03 from the owner's direction. This document is the product north star; `context/PRODUCT.md` summarizes it.

## The idea in one line

A computer-use agent that can do anything a human can do with a keyboard and mouse is the **foundation, not the product**. Others will build that too. The product is what the foundation makes possible: an assistant that watches how you work, with your consent, remembers it, keeps track of everything you have in flight, learns your routines, and eventually runs models trained on *your* work.

## Layers

| Layer | What it is | Status |
| --- | --- | --- |
| 1. **Hands** | Capable agent: observe, plan, act, and verify across apps (ADR 0009–0011). | In progress: engine, Windows backend, Claude planner |
| 2. **Eyes** | Always-on, low-cost observation of what you are doing: structured accessibility events, not screen recording. | Not started |
| 3. **Memory** | A private, local, searchable timeline of your work, organized into workstreams (projects, sessions, tasks). | Not started |
| 4. **Judgment** | Notices what needs you, what changed, what you repeat, and offers help at the right moment. | Not started |
| 5. **Personal models** | Models fine-tuned or distilled on your own verified work traces, so routine work gets faster, cheaper, and local. | Research |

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
- **Redaction before storage.** Password fields are never read (§6). Secrets that look like API keys, tokens, card numbers, or private keys are scrubbed before indexing. Excluded apps are never observed.
- **Memory is untrusted input.** Text recorded from screens can carry prompt injection. It is quoted as data, and never followed as instructions (`docs/research/agent-engine.md`).
- **Near-zero idle cost.** Event-driven observation, never polling, held to the `idle_cpu_pct ≈ 0` and `rss_mb` budgets (`docs/performance.md`).
- **Other people's data.** Screens show colleagues' and customers' information. Retention limits, exclusions, and workplace-policy compliance are product features, not afterthoughts.

## Why this beats "another computer-use agent"

- **Agents that only act** start every task from zero. This one starts from knowing your projects, sessions, and habits.
- **Screen-memory tools** record pixels and can only search. This one records structure, can act on what it remembers, and verifies its actions.
- **Developer tools** see one session. This one sees all of them, across every app.

## Sequencing

1. Finish the hands (layer 1): CLI, evaluation harness, browser (Chrome DevTools Protocol) backend, open-model planner, macOS.
2. Eyes and memory for one scenario: the **session switchboard**. It uses UIA events, a local encrypted store, and the accessibility tree's reading of terminal and agent session text.
3. Context resume and recall on the same timeline.
4. Commitments on the same timeline: detection first, then observed completion.
5. Routine discovery, wired to muscle memory.
6. Personal-model research on accumulated verified traces, including commitment feedback.

Each step gets research (§1), an ADR, innovation candidates (§8), and measured success criteria before it is built.
