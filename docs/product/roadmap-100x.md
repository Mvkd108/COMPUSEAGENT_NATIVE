# Roadmap: twelve ideas to make compuse 100× better

Date: 2026-12-04. Decision record: `docs/adr/0032-roadmap-100x.md`.

Each idea removes a cost. Together they aim at one model call and one approval per task. Each idea becomes its own ADR when it is built, and is kept only if measurement shows it wins (`AGENTS.md` §8). **Safety is fixed for every idea:** local validation, confirmation, the password rules and evidence-backed outcomes (§6).

| # | Idea | Removes | Metric it moves | Depends on | Phase | Status |
|---|---|---|---|---|---|---|
| 6 | **Goals as end states.** A task carries an observable end condition, checked locally on every observation. | The cost of verification, and false "done" claims | `success_rate` (no false commits); model calls (stop as soon as the goal holds) | — | A | **Built (ADR 0033)** |
| 7 | **Receipts and trust earned per action type.** A hash-chained before/after receipt for each action. Autonomy grows per action type with the verified track record. | Approval prompts, once trust is earned | Confirmations per task | 6 | A | **Receipts built (ADR 0034); skipping confirmations blocked by AGENTS.md §6 (external actions), owner decision needed** |
| 1 | **Compile the interface.** Verified recipes generalise into typed, parameterised app functions, exposed as tools. | Clicks and model calls for known flows | Model calls per task → about 0 | 6, muscle memory (ADR 0019), tools (ADR 0026) | A | **Slots built (ADR 0035); pass-1 calls 1.45 → 1.27** |
| 2 | **Predict, then observe only surprise.** Each action declares the expected change. Only differences from the prediction are observed and sent. | Observation bytes | `model_bytes_per_step` | 6 | A | **Change observations built, opt-in (ADR 0036); new bytes on step 2: 15 037 → 262** |
| 9 | **Pricing attention.** Interruptions carry an expected value learned from dismissals and actions. | Needless interruptions | Useful surfacings / all surfacings | companion (ADR 0022) | A | **Built (ADR 0037); unwanted interruptions 4 → 0 on the new day** |
| 12 | **A tiny local brain and a rare frontier brain.** One frontier call turns the intent into a plan in a small plan language. Local models ground, verify and recover. | Per-step frontier calls | Dollars per task | 1, 2, 6 | B | Planned |
| 8 | **Assistant-to-assistant contracts.** Structured `request{deliverable, due, acceptance}` carried alongside human messages. | Back-and-forth over deadlines and revisions | Messages per job | 6, companion | B | **Built (ADR 0043); paired jobs: 12 modelled extra client messages → 0** |
| 10 | **No interface of its own.** Output goes where the user already looks: mail drafts, notes, a message to themselves. | A new app to check | Time to see a result | MCP connectors | B | **Built (ADR 0044); 0 prompts per digest for a trusted draft tool; live trial pending** |
| 3 | **Shadow desktop.** Attempts run on a disposable twin (sandboxed profiles, headless apps, a copied job folder). Only the verified final difference is replayed, after approval. | Risk, and the cost of retries and best-of-N | Success with best-of-N; zero real side effects from failed attempts | 6, 7, live platforms | C | Planned |
| 4 | **Negative latency.** Predict the next request and pre-draft it in the shadow desktop. The user only approves or discards. | Waiting | Time from request to ready draft | 3, companion | C | Planned |
| 5 | **The user is the training set.** Consented demonstrations distilled each night into a personal on-device policy. | Generic behaviour | `success_rate` on this user's tasks | 1, live capture | C | Planned |
| 11 | **A shared map of every app.** Content-free, versioned app-structure maps. One user's repair fixes everyone. | Breakage from app updates | Mean time to repair after an app update | 1, a server and a privacy review | C | Planned |

**Phases:**
- **A** can be built and tested in this repository now.
- **B** needs a planner change or connectors.
- **C** needs live platforms, infrastructure, or the owner's approval for spending.
