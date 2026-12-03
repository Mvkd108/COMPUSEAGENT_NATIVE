# Market audit: where compuse stands, and whether it can win

Date: 2026-12-03.

**Question.** Who already ships what compuse is building? Where is compuse ahead, level or behind? What would it take to beat them?

**How each source was read:**
- **[opened]** I opened the page or file myself.
- **[fetched]** A fetch agent read the page and reported back. Its quotes are recorded here, but I did not open the page myself.
- **[search]** Only a search-engine summary was seen. These claims are unverified, and are labelled so.

## Sources

| Id | Source | How read |
|---|---|---|
| OSW | OSWorld-Verified results, `static/data/osworld_verified_results.xlsx` on os-world.github.io (now served from osworld-v1.xlang.ai). 1,075 rows, latest entry dated 2026-08-01. https://os-world.github.io/ | [opened], parsed locally |
| AD | Vercel Labs, *agent-desktop*, README, `main` branch, read 2026-12-03. Apache-2.0. https://github.com/vercel-labs/agent-desktop | [opened] |
| SP | Screenpipe (YC S26), README and LICENSE.md, `main` branch, read 2026-12-03. https://github.com/screenpipe/screenpipe | [opened] |
| CC | Anthropic, "Let Claude use your computer from the CLI". https://code.claude.com/docs/en/computer-use | [fetched] |
| OA | OpenAI, "Computer Use", ChatGPT Learn (redirected from developers.openai.com/codex/app/computer-use). https://learn.chatgpt.com/docs/computer-use | [fetched] |
| RC | Microsoft, "Retrace your steps with Recall". https://support.microsoft.com/en-us/windows/retrace-your-steps-with-recall-aa03f8a0-a78b-4b3e-b0a1-2eb8ac48701c | [fetched] |
| PO | Sarah Perez, "Poppy debuts a proactive AI assistant…", TechCrunch, 2026-05-13. https://techcrunch.com/2026/05/13/poppy-debuts-a-proactive-ai-assistant-to-help-organize-your-digital-life/ | [fetched] |
| RW | "readywhen Review 2026", aiagentslist.io (a third-party listing, updated 2026-10-19). https://www.aiagentslist.io/agents/readywhen | [fetched] |
| LM | "Meta acquires AI device startup Limitless", TechCrunch, 2025-12-05. https://techcrunch.com/2025/12/05/meta-acquires-ai-device-startup-limitless/ | [search] |
| WAA | WindowsAgentArena results on aggregators (Wizwand, BenchmarkList) | [search]; the numbers conflict, so none is used |
| HK | Hark Pro (Fast Company), Little Bird, Memories.ai | [search]; Fast Company returned 403 |

## 1. Acting on the computer (layer 1)

### What the leaders score

On OSWorld-Verified [OSW], the human baseline is 72.36%. The top entries, best score per system:

| Success | System | Type | Date |
|---|---|---|---|
| 90.19% | Intelligence-Indeed Agent | Agentic framework | 2026-07-25 |
| 85.96% | claude-fable-5 (Anthropic) | General model | 2026-08-01 |
| 83.64% | Pointer Agent with Opus 4.7 | Agentic framework | 2026-05-21 |
| 83.39% | claude-opus-5 (Anthropic) | General model | 2026-08-01 |
| 82.56% | Holo3-35B-A3B (H Company) | Specialized model | 2026-04-20 |
| 80.67% | Muse Spark 1.1 (Meta) | General model | 2026-07-09 |
| 73.30% | Qwen 3.7 Plus | General model, open weights | 2026-05-25 |

What these entries have in common:
- All of them allow 100 steps.
- All of them work from screenshots: "Additional a11y tree used = No".
- Frontier models alone now beat the human baseline. The best framework adds about 4 points over the best bare model.

### Shipping products

- **Claude [CC].** Desktop computer use on macOS and Windows, and in the CLI on macOS only. It is a research preview for Pro, Max and Ultra plans, and not for Team or Enterprise. It asks per app on first use. Esc stops it. It "flags potential prompt injection from on-screen content".
- **ChatGPT and Codex [OA].** Computer use on macOS and Windows, in supported regions. On Windows it runs in the foreground. It asks before using an app, "may also ask for permission before taking sensitive or disruptive actions", and cannot approve OS security prompts.
- **Vercel agent-desktop [AD].** Open source (Apache-2.0), written in Rust. It reads the accessibility tree on macOS (AX), Windows (UIA) and Linux (AT-SPI), and has no model inside. It offers 57 commands, refs scoped to a snapshot, headless actions that don't move the pointer, `--skeleton` maps for dense apps, `--stdin` for secret text, an MCP server, a C library, and notification commands. **This is the closest match to compuse's layer 1, and it is further along.**

### Where compuse stands

| Dimension | compuse today | Leaders |
|---|---|---|
| Benchmark success | **No number.** Nothing has run live. | 84–90% on OSWorld-Verified |
| Observation | Text accessibility tree, budgeted. 14.9 KB per step, measured (`docs/performance.md`), against an 8 KB target. | Screenshots (frontier models). Accessibility tree as JSON (agent-desktop). |
| Engine overhead | About 0.1 ms per step, measured on Linux. | Not published. A model call takes seconds. |
| Repeat tasks | Muscle memory replays verified recipes without calling the model (ADR 0019). | Not documented in CC, OA or AD. |
| Outcome honesty | Four outcomes. `committed` needs observed evidence (§6). | Not documented as a contract. |
| Platforms | Windows, macOS, Chrome (CDP). Type-checked, not run. | CC and OA: Windows and macOS, shipping. AD adds Linux. |
| Safety | The local validator decides, not the model. Confirmation for risky actions. Password fields never read. MCP tools treated as risky by default. | Per-app approval, sensitive-action prompts. |

**Verdict on layer 1.** compuse cannot beat the frontier labs on raw task success. Their models are the planner, and compuse calls them. What compuse can win on is the wrapper:
- cost and latency per task (text instead of images, replay instead of model calls);
- honest outcomes;
- safety rules the model cannot override;
- running inside the user's own second brain.

None of these advantages is measured yet. agent-desktop already covers much of the accessibility layer, and its code can legally be learned from, or copied with attribution (§5).

## 2. Watching and remembering (the observer)

- **Microsoft Recall [RC].**
  - Windows 11 on Copilot+ PCs only. Opt-in.
  - "A snapshot of your active screen will be saved every few seconds and when the content of your active window changes."
  - Encrypted, local, behind Windows Hello, with sensitive-information filtering.
  - Search and retrieval only. The fetched page describes no proactive reminders.
- **Screenpipe [SP].**
  - Captures the "full accessibility tree, OCR as fallback, transcription", locally by default, with optional encryption at rest.
  - Self-reported cost: CPU "approximately 5-20%", RAM "approximately 0.5-3 GB".
  - Its pitch has moved to *workflow discovery*, handed off to Claude Code, Codex, Zapier or n8n over MCP.
  - The license is a commercial license, **not open source**, so §5 forbids copying its code. Ideas are fine.
- **Limitless and Rewind [LM, search only, unverified].** Reportedly acquired by Meta in December 2025, with Rewind to be sunset.

**Where compuse stands.**
- The design is event-driven and diff-only (ADRs 0027–0029): zero work while nothing changes, and storage that grows with new text rather than with screen time. **It is unmeasured.** Screenpipe's 5–20% CPU is the bar to beat, measured on the same machine.
- compuse has no persistence and no encryption at rest yet. Recall and screenpipe both have them; it is table stakes.
- compuse has no audio and no OCR fallback.

## 3. Proactive assistant (the companion)

- **Poppy [PO].**
  - Pulls calendar, mail, iMessage and WhatsApp through connectors, with a Mac app for iMessage.
  - "Poppy's most powerful feature is likely its proactive suggestions."
  - Cloud LLMs with zero retention; on-device processing is only a hope for later.
- **readywhen [RW].**
  - Watches "the inbox, calendar and call notes for promises", with a morning brief of "what you promised, who is waiting".
  - Every action "waits for your OK".
  - Web only, cloud-hosted in the EU, 100+ OAuth connectors, free in beta.
  - **This is the closest match to the companion's commitment tracking.**
- **Little Bird, Hark Pro, Memories.ai [search only, unverified].** Reported to read the screen (Little Bird, cloud), act on the user's behalf (Hark), or index the screen on-device (Memories.ai with Qualcomm).

**Where compuse stands.**
- The companion detects requests, commitments, questions, deadlines, failures and security alerts. It closes them on evidence and limits interruptions.
- Scores on author-written sentences: development set ≥ 0.85, held-out set ≥ 0.70 (ADR 0022). This is weak evidence, and no competitor publishes accuracy to compare against.
- It reads the **screen locally**, where the connector products need OAuth to each service. That reaches apps without APIs, such as WhatsApp desktop, but depends on Electron accessibility, which is **not built yet**.

## 4. The combination

No source read here offers all four of:
1. local, consented screen observation;
2. commitment and request tracking with limited interruptions;
3. delegation to the user's *own* coding agents (Claude Code, Codex) to draft the work;
4. computer use with evidence-backed outcomes.

- Screenpipe comes closest on 1 and 3, but it is not open source and targets workflow discovery for teams.
- readywhen and Poppy cover 2, but in the cloud and through connectors.
- Claude and ChatGPT cover 4.

**That combination is the wedge.** The claim is limited to the sources above; products that weren't searched may exist.

## 5. Can we beat them? Honest answer

- **On raw computer-use success: no, not by ourselves.** The frontier models are the engine, so compuse should ride the best of them.
- **On the combined product, local and open source: plausibly.** But the competitors ship to real users, and compuse has **zero live runs**. Until it runs on real machines, every advantage above is a design claim.

## 6. What to do, in order

1. **Live testing on Windows and macOS.** Nothing else matters until the watchers, backends and delegation run for real.
2. **Get a benchmark number.** Run the engine on OSWorld or WindowsAgentArena tasks with a frontier planner. Report success, latency, tokens and dollars per task against the screenshot agents. Cost and latency per task is where compuse can win.
3. **Cut `model_bytes_per_step` below 8 KB.** It is over budget at 14.9 KB. Adopt agent-desktop's skeleton-then-drill-down idea for dense apps.
4. **Electron accessibility enablement.** Chat apps are the companion's main input.
5. **Encryption at rest, then persistence.** Recall and screenpipe set this bar.
6. **Vision fallback for canvas apps.** The OSWorld leaders show that screenshots carry the hard cases.
7. **Distribution.** Expose compuse's safe backend as an MCP server, as agent-desktop and screenpipe do, so Claude Code and Codex users can adopt it without switching tools.
8. **Re-run the comparison with numbers** once items 1, 2 and 5 are done.

## Open

- WindowsAgentArena: the aggregator numbers conflict, and the leaderboard of record was not opened.
- Pricing for Claude and ChatGPT computer use is not stated on the pages read.
- Little Bird, Hark and Memories.ai are search-only, so their claims are unverified.
