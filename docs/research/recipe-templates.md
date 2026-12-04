# Generalising verified recipes (idea 1)

Date: 2026-12-04. Decision record: `docs/adr/0035-recipe-templates.md`.

## Question

How can a recipe learned for one value ("search my notes for rust") replay for another ("… for budget") with no model call, without replaying the wrong thing?

## Sources

| Key | Source | Opened |
|---|---|---|
| [AWM] | Zora Zhiruo Wang, Jiayuan Mao, Daniel Fried, Graham Neubig. *Agent Workflow Memory.* arXiv:2409.07429 v1, 11 Sep 2024. https://arxiv.org/abs/2409.07429 | Abstract and Sections 1–3 read verbatim; the appendices were read only as a summary, so details taken from them are **unverified** |
| [ADR0019] | `docs/adr/0019-muscle-memory.md` (exact replay), this repository | Yes |

## What the source says

- **[AWM] §2.3** abstracts example-specific values with a language model: "replacing 'dry cat food' with a more general name '{product-name}'."
- **[AWM], abstract:** reports "24.6% and 51.1% relative success rate" gains on Mind2Web and WebArena.
- **[AWM] §3.2.2** warns: online induction "induces workflows from model-predicted trajectories that are not always correct, thus can lead to incorrect workflows that degrade model performance."
- **[AWM] §3.2.1:** agents struggle "identifying places to diverge from the workflow guidelines."

## What we adopt and change

- **Adopt:** abstract the values that vary into slots, so one learned flow serves many tasks.
- **Change 1: no model in induction.** Slots are found deterministically.
  - Candidates are the quoted strings in the task, plus the text the run typed.
  - A candidate is kept only if it:
    - occurs exactly once in the task;
    - is 2–256 characters long;
    - appears in a typed value or a target label;
    - does not overlap another slot.
  - At least 8 characters of fixed wording must remain, so a bare `"x"` never becomes a template that matches everything.
- **Change 2: only verified runs are recorded.** A run is recorded only if it committed, which requires an observed external side effect (ADR 0019). This addresses AWM's failure mode, where self-judged trajectories produce wrong workflows.
- **Change 3: divergence is handled by the existing replay guard.** If a bound target label is not on screen, replay stops and the model takes over (ADR 0019). Every replayed action still passes local validation and confirmation.

## Rejected

- **Language-model induction as in AWM:** a model call, and possibly wrong templates. Rejected; it could be added later as an offline proposal that must then pass the same checks.
- **Regular-expression templates written by the model:** untrusted, and they could match too much. Rejected.
- **Fuzzy matching or embeddings over tasks:** could match tasks with different meanings. Rejected.

## Open

- Slots that appear only in URLs (navigation) are not generalised.
- Unquoted values the run never typed are not generalised, for example "change the language to german", where German is selected rather than typed.
- Whether a frontier model should propose slot names (typed functions with named parameters) for exposure as tools (ADR 0026) is unmeasured.
