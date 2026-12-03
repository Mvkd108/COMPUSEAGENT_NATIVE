# Scenarios and the base layer they share

Written 2026-12-03 from the owner's direction:

> "There's a lot of information available on the computer which the user misses out on. You are going to be the person who is going to be more responsible and step in and remind the user, do things for the user."

## Where this fits

This is one part of the same product, not a change of direction. The product stays a **second brain with hands** (`docs/product/vision.md`):
- it observes and remembers;
- it has its own computer use;
- it calls MCP tools;
- it learns routines.

This document adds the **proactive, responsible** behaviour on top, and works out the base layer it shares with everything else.

Three principles come from the owner:

- **Use what already exists.** The user's tools already hold memory and skill: their Claude account knows how they edit videos, their chat apps hold the history, their calendar knows their week. The product draws on them instead of duplicating them.
- **Delegate when another agent is better placed.** Claude with FFmpeg edits the video. Claude Code fixes the bug. Our own computer-use agent covers anything with a UI that no tool covers, and drives the other tools when needed.
- **Be the responsible one.** Notice what the user would miss, say something at the right moment, assign the right agent or tool with the right context, and follow up until the thing is actually done.

In one line: **notice → judge → step in → act or delegate → follow through.**

## Thirty scenarios

Column key:
- **Signals**: where it is noticed.
- **Step in**: what the product does.
- **Delegate to**: who does the work.
- **Done when**: the evidence that closes it.

| # | Scenario | Signals | Step in | Delegate to | Done when |
| --- | --- | --- | --- | --- | --- |
| 1 | A client sends a video in chat: "cut to 60 s, captions, by Friday" | chat text, attachment, link | Records the request. Reminds on Thursday if nothing has happened. Offers to start it. | Claude (the account that knows the user's FFmpeg workflow), briefed with the file, the instructions and the deadline | The edited file is sent back in that thread |
| 2 | The client replies "change the music at 0:32" | the same thread | Reopens the job and links it to the earlier brief and output | The same agent, given the earlier context | The revision is sent |
| 3 | An agent session waits for approval while the user is elsewhere | agent hooks | Switchboard queue, with the reason | — (the user decides) | The session resumes |
| 4 | CI fails on the user's PR after they moved on | browser or email notification, GitHub via MCP | "PR #412 failed lint 20 minutes ago" | Claude Code, on a branch, with the log | CI is green |
| 5 | A review request sits for two days | email or GitHub notification | Reminds, with a ready summary of the diff | Claude Code writes a pre-review summary. The user reviews. | A review is submitted |
| 6 | Someone asked a question in a DM; the user read it and never answered | chat text: a question, no reply from the user | "Priya asked about the API keys rotation yesterday, still unanswered" | Draft a reply for the user to edit | The user replied |
| 7 | The user promised "I'll send it tomorrow" | the user's own outgoing text | Commitment, with a due reminder | Whatever the commitment needs | The promised item was sent |
| 8 | A bill or invoice is due (email) | email text: amount, due date | Reminds three days before. Offers to open the payment page. | Computer-use agent prepares it. **The user confirms payment.** | A payment confirmation is seen |
| 9 | A free trial is about to convert to paid | email | "Trial of X converts on the 12th for $30" | Agent opens the cancellation page, if asked | Cancellation is confirmed, or the user dismisses |
| 10 | Flight check-in opens | confirmation email, calendar | Reminds at check-in time | Agent fills the check-in, and the user confirms | A boarding pass is seen |
| 11 | Meeting tomorrow needs a deck someone mentioned in a thread | calendar, chat or email references | Prep packet: agenda, the linked doc, open items with these people | An agent drafts talking points | The meeting starts with the packet opened |
| 12 | A meeting ends with "you'll send the numbers" | captions or meeting notes in an allowed app | Commitment owned by the user | Spreadsheet or data agent | Numbers sent |
| 13 | Two meetings overlap after an invite is accepted | calendar | Flags the conflict | Draft a decline or reschedule | Resolved |
| 14 | The same error recurs across terminal sessions | terminal text, agent hooks | "This failed 4 times since 10:00" | Claude Code investigates and reports back | The error stops |
| 15 | A long render, export or build finishes | window title or progress, notification, file appears | "Export done. Send it to Alex?" | A messaging step, which the user confirms | Sent |
| 16 | Files a client delivered land in Downloads | filesystem | Links them to that client's job | — | Filed to the job |
| 17 | Production alert email or page | email, notifications | Escalates above everything else, with a summary | Claude Code or a runbook agent, read-only first | The alert resolves |
| 18 | Receipts arrive all month | email | Collects them silently | An agent compiles the expense report at month end | The report is submitted |
| 19 | An invoice the user sent is 30 days unpaid | sent mail, no payment seen | Offers a polite follow-up draft | Draft. The user sends. | Payment seen |
| 20 | A bug report from a user in Discord | chat | "Looks like a bug report about checkout" | Agent files an issue with repro steps. Claude Code attempts a fix. | Issue closed |
| 21 | A collaborator asks something answered last month | chat | Surfaces the earlier answer | Draft a reply quoting it | Replied |
| 22 | A security alert: "new sign-in from …" | email or notifications | Surfaces immediately. Never reads credentials. | — (the user acts) | The user acknowledged |
| 23 | End of day with uncommitted work or an unpushed branch | git status through an agent or terminal | Gentle reminder | Agent commits to a branch, and the user approves | Pushed |
| 24 | Two agent sessions edit the same repository and branch | agent hooks (cwd) | Warns before they collide | — | One moves |
| 25 | A commitment is due, but the calendar is full | commitments plus calendar | "You can't fit the edit before Friday. Ask Alex for Monday?" | Draft a message | Renegotiated or done |
| 26 | Switching back to a project after a week | focus moves to that project's apps | Context packet: where you left off, what changed, open items | — | — |
| 27 | Weekly routine, for example Monday analytics | repeated sequence seen | "Do the usual Monday report?" | Muscle-memory replay or agent | Report produced |
| 28 | A form or document shared for signature or comment, with a deadline | email or notification | Reminds before the deadline | Agent prepares. **The user signs.** | Signed or commented |
| 29 | A package needs action (customs fee, missed delivery) | email or SMS mirrored to desktop | Reminds, with a link | Agent opens the page. The user pays. | Resolved |
| 30 | A delegated agent finished, but nobody looked at the result | switchboard, agent hooks | "The video draft from 14:10 is ready for review" | — | The user reviewed |

## What every scenario needs: the base layer

Reading the table by column gives eight capabilities, and every row uses most of them.

1. **Perception (sources).** Each source is opt-in per app:
   - accessibility text from allowed apps (chat, email, browser, terminal);
   - OS notifications;
   - agent hooks (ADR 0021);
   - read-only MCP connectors (mail, calendar, chat, GitHub);
   - filesystem events.

   All of them feed one stream of **observations**, each with provenance (app, window, thread, time) and redacted on arrival.
2. **World model.** A small local graph of the things the user deals with:
   - people;
   - conversations and threads;
   - artifacts (files, links);
   - jobs and commitments, with owner, counterpart, due time and status;
   - calendar events;
   - projects;
   - agent sessions.

   It is built incrementally from observations, and every fact points back to its evidence.
3. **Detectors.** Small, independent recognizers that read observations and the world model, and propose **items**:
   - request and commitment (research: `docs/research/commitments.md`);
   - an unanswered question;
   - a due date;
   - a failure or alert;
   - "finished";
   - a conflict;
   - a repeat;
   - a security alert.

   Each item carries its evidence and a confidence.
4. **Attention engine.** It decides *whether and when* to say something:
   - urgency, from the due date and kind;
   - context, such as the user opening the related app, or an idle moment;
   - deduplication and snoozing;
   - an interruption budget per hour.

   It is the difference between a responsible assistant and a nag.
5. **Interventions.** A short menu:
   - remind;
   - show a context packet;
   - draft (for the user to send);
   - ask a question;
   - dispatch.
6. **Delegation fabric.** It assigns work to the best executor, existing or ours:
   - Claude Code and Codex in headless mode;
   - the user's Claude account through its app or API;
   - MCP tools;
   - our own computer-use agent for anything with a UI.

   It hands each one a **brief**: goal, context, artifacts, constraints, acceptance criteria, and what needs the user's confirmation. It tracks the run through the switchboard and collects the result.
7. **Follow-through by evidence.** An item closes only when its outcome is observed: the file sent, the PR green, the payment confirmed. This is the same rule as `AGENTS.md` §6. Otherwise the item stays open and comes back.
8. **Trust layer, across everything.**
   - Per-source consent.
   - Redaction before storage.
   - Captured text is untrusted data, never instructions.
   - User confirmation for external, financial, credential and irreversible actions.
   - A visible log of what was noticed and done, plus pause and forget.

**Learning** rides on top: accept, dismiss and edit feedback tunes the detectors and the attention engine, and repeated sequences become routines (ADR 0019).

## Build order (base first, then scenario specifics)

1. **Core, platform-neutral and testable here.** The observation schema, the world-model store, the detector interface, the attention engine, the item lifecycle, and the delegation brief and executor interface.
2. **Sources, one at a time.**
   - Screen accessibility text on Windows, through UIA events, and on macOS, through AX notifications.
   - Electron chat apps: on macOS, setting the documented `AXManualAccessibility` attribute on the app; on Windows, still open.
   - OS notifications.
   - Read-only MCP connectors.
3. **Detectors in scenario order:** requests and commitments (1, 7, 12), unanswered questions (6), due dates (8–10, 28), failures and finishes (4, 14, 15, 30).
4. **Executors:** Claude Code and Codex headless, MCP tools (client for spec 2026-07-28), and our computer-use agent.
5. **The evaluation harness for the base layer.** Scripted days of observations, each with expected items, interventions and closures, scored on:
   - precision of interventions;
   - missed items;
   - interruptions per hour;
   - time to surface;
   - closure correctness.

   Measured like everything else (§4).
