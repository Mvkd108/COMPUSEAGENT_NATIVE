# Reaching 80–90% on OSWorld with a cheap model

Date: 2026-12-03.

**Question.** Can compuse reach 80–90% success on OSWorld-Verified with a cheap model? Which techniques get there? What do prompt reducers such as caveman teach us?

**How each source was read:** [opened] means I read it myself. [search] means only a search summary was seen, so the claim is unverified.

## Sources

| Id | Source | How read |
|---|---|---|
| OSW | OSWorld-Verified results spreadsheet, os-world.github.io, latest entry 2026-08-01 | [opened], parsed locally |
| H3 | H Company, *Holo3-35B-A3B* model card, Hugging Face, Apache-2.0. https://huggingface.co/Hcompany/Holo3-35B-A3B | [opened] |
| H31 | H Company, *Holo-3.1* model list (0.8B, 4B, 9B, 35B-A3B, plus FP8, NVFP4 and GGUF builds), Hugging Face API, all Apache-2.0 | [opened]; the cards' scores are images and were not read |
| CV | Julius Brussee, *caveman*, README, `main`, Apache-2.0 (LICENSE read). https://github.com/JuliusBrussee/caveman | [opened] |
| T2 | caveman, `docs/technical/trim-2.md`, `main` | [opened] |
| AD | Vercel Labs, *agent-desktop*, README (see `market-audit.md`) | [opened] |
| CW | "CAVEWOMAN", Adobe Research, arXiv:2606.24083, as cited by CV | **not opened**; only CV's one-line summary is used |
| MD | Kuba Guzik, "I Benchmarked the Viral Caveman Prompt…", Medium: 14–21% savings on coding tasks | [search], unverified |

## Findings

### F1. A cheap model already reaches the low 80s

- [OSW] lists **Holo3-35B-A3B at 82.56%** (Specialized model, 100 steps, single rollout, 2026-04-20).
- [H3] says the model is a sparse mixture-of-experts with "35B total / 3B active parameters". It says the model "achieves a **77.8%** score on OSWorld-Verified".
  - **The two numbers disagree.** The card's figure may be an earlier run. Both are recorded here, and the official sheet is followed.
  - [H3] also claims "SOTA performance at a fraction of the inference cost of leading proprietary models".
- The weights are Apache-2.0 and fine-tuned from Qwen3.5-35B-A3B. A GGUF build of Holo-3.1-35B-A3B exists [H31], so it can run locally.
- Other cheap or open entries in [OSW]: MiniMax M3 75.19%, Qwen 3.7 Plus 73.30%, Kimi K2.6 73.06%. 7–9B models sit at 30–48% (UI-TARS-1.5-7B 29.6%, EvoCUA-8B 46.1%, autoglm-os-9b 48.0%).
- **The gap that matters:** the top general model scores 85.96% and the top framework 90.19%. A cheap model alone is at 77.8–82.6%. Closing the last 5–10 points cheaply is the job.

### F2. The leaders work from screenshots

- Every top-25 entry in [OSW] has "Additional a11y tree used = No" and "Additional coding-based action = No".
- compuse observes the accessibility tree as text. No leaderboard entry tests that combination with a cheap model, so **its success rate on OSWorld is unknown**.

### F3. Best-of-N rollouts add about 5 points

- Simular's Agent S3 with Opus 4.5 scores 67.46% with one rollout and 72.58% with best-of-10 judging (with GPT-5) [OSW].
- With a cheap model, ten rollouts can cost less than one frontier rollout. But a rollout on the user's real desktop has side effects, so best-of-N only works in a sandbox, or over *plans* rather than over *executions*.

### F4. What caveman does, and what it says not to do

- **The voice ("say less")** shortens the agent's *answers*. On ten developer questions, `/caveman` was 3% shorter than "Answer concisely" and `/ultracave` 35% shorter [CV]. compuse's planner already replies in compact JSON, so this mostly doesn't apply.
- **"Read less" with trim-2** shrinks the *tool output* the model reads, never the user's prompt.
  - On 32 tasks with Sonnet 5.5: 32 of 32 passed, session input tokens −16.3%, cost −42.9%. The cost drop is larger because shrinking fresh tool output cut prompt-cache writes by 57.2% [CV]. That was `n=1` per task.
- **Do not compress the user's prompt.** [CV] cites Adobe [CW]: "cavemanning *your* prompt makes answers worse". This is second-hand; the paper was not opened.
- **How trim-2 works** [T2]:
  - It is a **3.6 MB two-stage gradient-boosted tree ensemble**: 701 trees over 134 features per line, then 641 trees over 174 features that add context.
  - Features include BM25 match to the query, line kinds, templates, distance to errors, and sub-identifier matches.
  - An exact O(N) Viterbi pass picks the lines to keep under a token price λ, with "rails" that always keep the top lines, block headers and error lines.
  - Output is a verbatim subset of the lines, in order. Removed runs become `… N lines …` markers, and the originals stay recoverable.
  - It takes 4.7 ms for about 8 KB of input on one core, in pure Go, with deterministic output.
  - **How it was trained (library, data, labels) is not stated in the parts read.**
- **The transfer to compuse is direct.** An accessibility snapshot is a list of elements, just as a tool result is a list of lines, and the task is the query. A query-conditioned element selector, small, local and deterministic, can cut the observation to the elements this step needs. Removed elements stay retrievable.

### F5. agent-desktop's dense-app trick

[AD] maps dense apps first (`snapshot --skeleton … -i --compact`), then drills into one region (`--root @ref`). That is a two-level observation: the model picks a region, then sees only that region.

## Open

- trim-2's training method. The repository may document it elsewhere: read `engine/trim2` before training our own.
- Licence and contents of the OSWorld verified trajectories on Hugging Face, which could be training data.
- Holo3 on *text* accessibility input: it is a vision-language model, trained on screenshots.
