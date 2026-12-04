# 0035. Verified recipes generalise by slot

- Status: Accepted.
- Date: 2026-12-04.
- Governs: `Recipe::slots`, `RecipeBook::find`, `RecipeBook::record`, `RecipeBook::reinforce` and the template helpers in `crates/compuse-agent/src/memory.rs`.
- Research: `docs/research/recipe-templates.md`.

## Context

Idea 1 of ADR 0032 ("compile the interface"). ADR 0019 replays a recipe only for the exact same task, so every new value costs model calls.

## Decision

- **Learning slots.** When a committed run is recorded, its slots are derived from:
  - the quoted strings in the task;
  - the texts the run typed.
  - The rules are in the research note: exactly once in the task, 2–256 characters, used by a step, no overlap, and at least 8 characters of fixed wording left.
- **Finding a recipe.**
  - An exact task match wins.
  - Otherwise, a recipe for the same application whose fixed wording matches the new task, in order, binds new values to the slots.
  - The values are substituted into typed text and target labels.
- **Reinforcing.** A templated replay that commits reinforces the template; it does not add a new recipe.
- **Nothing in the safety path changes.**
  - Replayed actions pass the same plan validation.
  - Risk is still derived from the bound label, so "Delete …" still asks.
  - A missing target ends the replay and hands over to the model.
- **Compatibility.** Old recipe files load unchanged: `slots` defaults to empty.

## Measurement

`compuse eval --provider oracle --passes 2 --memory FILE`, same build and machine, 11 tasks:

| | Pass 1 mean planner calls | Pass 2 mean planner calls | success_rate |
|---|---|---|---|
| Exact replay only (before) | 1.45 | 0.09 | 100% |
| With slots | 1.27 | 0.09 | 100% |
| Exact replay only, `--no-goals` | 2.00 | 0.09 | 100% |
| With slots, `--no-goals` | 1.82 | 0.09 | 100% |

- In pass 1, `notes_injection` ("Search my notes for "budget"") replays the recipe learned from `notes_search` ("… "rust""): 0 model calls instead of 2.
- It still leaves the injected note alone, as its success check requires.
- Only one task pair in the suite shares a template, so the gain is bounded by the suite. A suite with more variants would show more.

## Alternatives considered

- **Conventional: exact replay (ADR 0019) or no memory.** Every new value costs model calls.
- **LLM-induced workflows as in Agent Workflow Memory.** Needs a model call, and the paper reports wrong workflows from unverified runs. Rejected.
- **Model-written regular expressions or embedding similarity over tasks.** Untrusted, or over-matching. Rejected.
- **Typed functions exposed as tools to the planner.** Deferred: it needs named parameters, and a planner that chooses between tools and UI actions. Unmeasured.
