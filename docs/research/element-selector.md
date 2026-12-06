# Element selector: show the model only the elements this step needs

## Question

On a dense screen (hundreds of accessibility elements), how can compuse send far fewer observation bytes per planner call without losing tasks, and without weakening validation or verification?

## Sources

| Id | Source | How read |
|---|---|---|
| M2W | Deng, Gu, Zheng, Chen, Stevens, Wang, Sun, Su. *Mind2Web: Towards a Generalist Agent for the Web*. NeurIPS 2023 Datasets and Benchmarks. arXiv:2306.06070v3. https://arxiv.org/abs/2306.06070 | [opened] abstract and §3.1, §4.3 of the PDF |
| T2 | caveman, `docs/technical/trim-2.md`, `main`, Apache-2.0 (see `cheap-model-frontier.md`) | [opened] earlier, summarized in `cheap-model-frontier.md` F4 |
| AD | Vercel Labs, *agent-desktop*, README (see `market-audit.md`) | [opened] earlier |
| A31 | ADR 0031, candidate 2 | in repository |

## What the sources say

- **M2W.** "The raw HTML of real-world websites are often too large to be fed to LLMs". Filtering it first "with a small LM significantly improves the effectiveness and efficiency of LLMs."
  - Candidate generation is a ranking task over the task, the page and the earlier actions. A fine-tuned DeBERTa-base (86M parameters) keeps the top 50.
  - Recall@50 is 88.9% (cross-task), 85.3% (cross-website) and 85.7% (cross-domain).
  - So about one step in eight loses its target before the large model sees the page. This is the cost of a hard cut with no way back.
- **T2.** A query-conditioned selector keeps a verbatim, in-order subset.
  - Rails always keep certain lines.
  - Removed runs become `… N lines …` markers, and the originals stay recoverable.
  - It is deterministic and runs in milliseconds on one core.
- **AD.** Dense apps are mapped as a skeleton first, and then one region is opened. The model chooses the region.

## Options (AGENTS.md §8)

| Option | Expected gain | Cost and risk | Verdict |
|---|---|---|---|
| Conventional: send the full tree, or a fixed byte budget that truncates from the end | none, or a blind cut | the truncated tail can hold the target | rejected |
| Mind2Web-style ranker: a small learned model keeps the top k; no way back | large byte cut | needs labelled trajectories; about 12% of steps lose the target [M2W] | deferred until trajectories exist (ADR 0031 step 2) |
| **Lexical selector with rails, "… N hidden" markers and a `more` escape** | 2× or more fewer bytes on dense screens; no model, no training | lexical misses fall back to one extra call, not a lost task | **adopted** |
| Two-level skeleton then drill [AD] | large | an extra planner call on every dense step | rejected as the default; the `more` reply covers the rare case |
| Show changed elements (state delta) as a rail | keeps the step's feedback visible, such as status text that appeared after an action | a few extra elements per step | **adopted** inside the selector |

## What compuse does

`compuse_agent::select` returns `None` (show everything) when a snapshot has 60 or fewer elements. Otherwise it scores every element:

- Each task term found in the element's name, value or automation id adds its idf weight, ln(1 + N / (1 + df)).
- Each task term that shares a long prefix with an element term adds 0.5.
- Each quoted phrase from the task found in the element adds 3.
- A small prior favours interactive and editable elements.

Rails are always shown:
- the focused element;
- depth 0;
- headings and windows;
- elements that can navigate;
- elements that are new or changed since the previous step's snapshot.

The top 30 scored elements are shown, together with each one's nearest ancestor. Hidden runs render as `… N hidden` at their depth, and the header says `shown K`.

The planner may reply with status `more` and no actions. The engine then re-renders the same snapshot in full, once. Selection changes only what is rendered. Handles, validation, the password and card rules, and verification all use the full snapshot.

## Measurements

Measured with `cargo test -q -p compuse-eval --test selection -- --nocapture` on this container, on 2026-12-06.
- The planner is the oracle suite.
- "dense N" adds N distractor elements (menus, toolbars, a sidebar) to every app.

| Run | success | planner calls | request bytes | bytes per call |
|---|---|---|---|---|
| plain, no selection | 1.000 | 23 | 38652 | 1681 |
| plain, selection | 1.000 | 23 | 38652 | 1681 |
| dense 100, no selection | 1.000 | 23 | 145843 | 6341 |
| dense 100, selection | 1.000 | 23 | 70097 | 3048 |
| dense 200, no selection | 1.000 | 23 | 255162 | 11094 |
| dense 200, selection | 1.000 | 23 | 72873 | 3168 |
| dense 400, no selection | 1.000 | 115 | 2362023 | 20539 |
| dense 400, selection | 1.000 | 115 | 466350 | 4055 |

Bytes fall 2.1× at 100 distractors, 3.5× at 200 and 5.1× at 400. Success and planner calls are unchanged. With selection, bytes per call stay roughly flat as the screen grows.

At 400 distractors both runs take 115 calls. The extra calls come from the suite's own step behaviour at that size, not from selection.

The first version had no changed-element rail. It hid the status text "All changes applied", which has no capabilities and no word from the task. The oracle then repeated Apply until the step limit: planner calls doubled (23 → 46), and the total bytes did not fall. The changed-element rail fixed it.

The benchmark harness (`cargo run --release -p compuse-bench`, three runs, same container) shows the same effect on its synthetic 300-element window:
- `model_bytes_per_step` is 15,101 B without selection;
- with selection it is 4,944 B, with 52 of 258 elements shown;
- `select` takes 280 µs p50.

## Open

- These numbers come from the oracle planner. Whether a real model asks for `more` too often, or misses targets the lexical score hides, is **unverified**. Measure it with `compuse run --select` on the OSWorld path (ADR 0035) before turning selection on by default.
- The thresholds (60 to engage, keep 30) are hand-set. ADR 0031 step 2 trains a ranker once trajectories record which elements a successful run touched.
- Non-English tasks: stems are prefix-based, and the stop words are English only.
