# Showing the model only the elements that matter

Date: 2026-12-05.

## Question

On a crowded screen, which elements should the planner see? How do we cut `model_bytes_per_step` well below its 8 KB budget without hiding the element the task needs?

## Sources

1. **Deng, X., Gu, Y., Zheng, B., Chen, S., Stevens, S., Wang, B., Sun, H., Su, Y. "Mind2Web: Towards a Generalist Agent for the Web."** NeurIPS 2023 (Spotlight), arXiv:2306.06070 v3, 9 Dec 2023, https://arxiv.org/abs/2306.06070. Read through a fetch agent that opened the abstract and the HTML full text.
   - In MindAct, "a fine-tuned small LM is used to rank the elements present on a webpage, yielding a small pool of promising candidates". The ranker is a DeBERTa-base cross-encoder over (task + previous actions, element).
   - The top 50 candidates go to the large model.
   - Its ranker reaches "88.9% / 85.3% / 85.7% Recall@50" on the Cross-Task, Cross-Website and Cross-Domain test splits.
2. **trim-2**, as recorded in `docs/research/cheap-model-frontier.md` [T2]. It shrinks tool output, not the prompt: 32 of 32 tasks passed with fewer input tokens.
3. **ADR 0031, candidate 2.** Build the selector with hand-set features first, measure it on `model_bytes_per_step`, then train it once trajectories exist.

## What we adopt

- **A local ranker scores every element** against the task and recent history, and the top 60 are kept. 60 matches Mind2Web's top-50 pool plus room for ancestors. Like MindAct, the ranker conditions on the task and previous actions.
- **The ranker is hand-written for now, not learned.** It uses term overlap with the name and value, focus, recent targets, typing intent, and navigation capability. There are no labelled trajectories to train on yet (ADR 0031).
- **Ancestors are kept**, so the tree still reads correctly. Hidden runs become one marker line each: `eN … K hidden`.
- **Mind2Web's ranker misses the target 11–15% of the time** at k=50. We therefore never make a miss fatal. The planner can reply `{"do":"show","ref":"eN"}`, and the next request carries the full observation. `show` never reaches the app.
- **Selection is skipped on small screens** (fewer than 80 elements) and is opt-in (`--select-elements`, `Engine::with_element_selection`).

## Measurements

| Measurement | Full | Selected |
|---|---|---|
| Benchmark request, 300-element window (`model_bytes_per_step`) | 14 994 B | 4 949 B, under the 8 KB budget |
| Selection cost (p50) | — | 29 µs; the first version allocated per element and took 93 µs |
| `todo_big_complete`, oracle, bytes per call | 17 688 | 5 970; same calls, PASS |
| `todo_big_delete`, oracle, bytes per call | 17 710 | 5 235; same calls, PASS |
| `notes_big_search`, oracle, bytes per call | 10 251 | 3 898; same calls, PASS |
| `todo_big_delete --no-goals` | 2 calls, 35 346 B in total | 3 calls, 28 197 B in total. Confirming that something is *absent* needs one `show`. |
| The 11 small tasks | — | Unchanged; selection does not activate |

These numbers come from the oracle planner. The oracle asks for `show` whenever its target is hidden, so it measures the cost of a recall miss, not how often a real model asks.

## Open

- **Live recall is unmeasured.** We don't yet know how often a real model asks for `show`, or acts wrongly instead of asking. This needs a real-model eval, which costs money and needs owner approval.
- **The ranker is untrained.** Train a tree model on the elements successful runs touched, as ADR 0031 plans.
- **Selection is not combined with change observations.** When both are on, follow-up turns send changes in full and selection applies only to full observations.
- **`show` reveals the whole screen.** Revealing only one region would be smaller, but needs a stable way to address regions.
