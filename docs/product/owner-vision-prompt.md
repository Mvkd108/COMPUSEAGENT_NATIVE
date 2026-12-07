# Product vision: from a capable agent to a companion that knows your work

Written 2026-12-03 from the owner's direction. This document is the product north star; `context/PRODUCT.md` summarizes it.

## The idea in one line

**A second brain with hands.**

- **It watches** closely, with your consent. From what it sees, it infers what is going on without being told.
- **It remembers** what you were asked and what you promised, even when you forget.
- **It reminds you** at the right moment, and offers to do the work: "want me to put an agent on it?"
- **It acts** through real computer use (any app, keyboard and mouse) and through tools exposed by MCP servers.
- **It learns your routines**, so the next time the same kind of work arrives, it is nearly one click.

A computer-use agent that can do anything a human can do is the **foundation, not the product**. Others will build that too. The product is what the foundation makes possible: an assistant that knows your work, keeps track of everything in flight, learns your routines, and eventually runs models trained on *your* work.

Both halves must be best-in-class: the computer-use agent itself must be very capable across real apps, browsers, and MCP tools, and the active helper layer on top uses those hands to make the user faster, sharper, and more effective.

## Worked example: the video someone sent you

The owner edits videos for people. A typical case:

1. **Observe.** In a chat app, a client sends a video link or file: "cut this to 60 seconds, add captions, need it by Friday". The observer captures the conversation as accessibility text, redacted, from an allowed app. No screenshots are taken.
2. **Understand.** An interpreter recognizes a *request made of you* and records a commitment:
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
   - It never sends anything to the client without your confirmation, because external actions require it.
6. **Close the loop.** When the observer sees the finished video sent back in that thread, the commitment is marked done, from observed evidence.
7. **Learn the routine.** After a few of these, the sequence is recognized: request -> download -> editor -> export -> reply. The next request becomes "do the usual?", replayed through muscle memory with every safety gate intact.

That single loop runs through every layer: eyes, memory, judgment, hands, and routines. It is the yardstick for the observer: **the observer is good enough when this example works without the user saying anything.**

## Layers

| Layer | What it is |
| --- | --- |
| 1. **Hands** | Best-in-market computer-use agent: observe, plan, act, and verify across apps, browsers, and external MCP tool servers, with external-action confirmation gates and routine replay. |
| 2. **Eyes** | Always-on, low-cost observation of what you are doing: structured accessibility events (never screen recording) and agent hooks. Interpreters turn raw text into meaning: requests, commitments, artifacts, and people. |
| 3. **Memory** | A private, local, DPAPI-encrypted searchable timeline of your work, organized into workstreams (projects, sessions, tasks). |
| 4. **Judgment** | Notices what needs you, what changed, what you repeat, and offers help at the right moment (session switchboard, context resume, recall, commitments, collision/drift warnings, digest, routine discovery, stuck detection, voice). |
| 5. **Personal models** | Models fine-tuned or distilled on your own verified `(observation, action, observed effect, outcome)` traces, gated by evaluation suites. |

## First user: the developer running many sessions at once

A developer building several products in parallel may have 15-20 agent sessions (Claude Code, Codex, terminals, browsers, CI, PR reviews) open across windows and desktops. Today the human is the scheduler: polling windows, remembering which session asked a question, losing context when switching. That is the first problem to solve.

### Scenarios, in order

1. **Session switchboard:** "What needs me right now?" — live prioritized queue across agent sessions and terminals from accessibility text, stating *why* each session needs you.
2. **Context resume:** "Where was I on project X?"
3. **Recall:** "Find the error I saw yesterday in the staging logs."
4. **Commitments:** "What did I promise, and to whom?" — with observed loop closure.
5. **Collision and drift warnings.**
6. **Daily digest and stand-up draft.**
7. **Routine discovery -> one-click automation.**
8. **Stuck detection.**
9. **Voice.**

## Non-negotiables for an always-watching product

- **Opt-in, visible, pausable.** Observation is off by default, shows a persistent indicator, pauses with one hotkey, and enforces per-app allow/exclude lists.
- **Local-first.** Timeline, index, and personal models live on the device, encrypted at rest with OS key store (DPAPI on Windows).
- **Structured, not pixels.** Accessibility text and events instead of screenshots.
- **Redaction before storage.** Password fields are never read; secrets (API keys, tokens, card numbers, private keys) are scrubbed before indexing.
- **Memory is untrusted input.** Screen text is quoted as data, never followed as instructions.
- **Near-zero idle cost.** Event-driven observation, never busy polling.
- **Other people's data.** Retention limits, exclusions, and workplace-policy compliance are first-class features.
