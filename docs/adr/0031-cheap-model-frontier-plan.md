# 0031. Goal: 80–90% on OSWorld-Verified with a cheap model; the plan

- Status: Proposed. Nothing here is measured yet.
- Date: 2026-12-03.
- Governs: the order of work on the planner, the observation and the evaluation (`compuse-agent`, `compuse-eval`, the backends).

Research: `docs/research/cheap-model-frontier.md` and `docs/research/market-audit.md`.

## Goal

**Primary metric: success per dollar.** The target is OSWorld-Verified success of 80–90% at a model cost per task that is a small fraction of a frontier-model agent's. Both numbers must be measured on the same task set (`AGENTS.md` §4).

## Conventional solution (§8 step 1)

A frontier vision model on screenshots, up to 100 steps, one rollout: claude-fable-5 at 85.96% [OSW]. Every step costs a frontier-model call with an image. compuse would only be a wrapper around that cost.

## Candidates (§8 step 2), ranked by expected gain over cost and risk

| # | Candidate | Metric it targets | Evidence | Cost and risk |
|---|---|---|---|---|
| 1 | **Cheap executor, frontier escalation.** A cheap model, local or hosted (Holo3/Holo-3.1, Apache-2.0, 3B active), runs every step. Escalate to a frontier model only when a local check fails or the cheap model is unsure. | Dollars per task, 10× or more | Holo3 77.8–82.6% alone [OSW, H3] | It is a vision model, so it needs screenshots (see 4). The escalation rule needs tuning. |
| 2 | **Query-conditioned element selector, trim-2 style.** A small gradient-boosted model scores each accessibility element against the task and the recent history. A Viterbi pass picks a budgeted subset. Unpicked regions collapse to markers the planner can expand. | `model_bytes_per_step` 3–10×; tokens; latency | trim-2: 85.7% fewer tool-output tokens, 32 of 32 tasks passed [CV] | Needs labelled data: which elements a successful run touched. Inference in Rust is trivial: tree walks. |
| 3 | **Code actions where an app has an API.** One script instead of 20 clicks: spreadsheet formulas, settings, files, VS Code commands. | Steps per task 5×; success on spreadsheet-heavy tasks | caveman "Blocks": 397 → 76 tokens [CV]. On OSWorld the top entries don't use code actions, so this is untried headroom (unverified gain). | Code is powerful. Every script must pass the same local validation and confirmation (§6). |
| 4 | **Hybrid observation.** Accessibility text by default. A screenshot crop only where the tree is poor (canvas, unnamed controls), decided locally per region. | Tokens 3× compared with all-screenshot | The leaders are screenshot-only (F2); the accessibility tree is far smaller | Two observation paths to maintain. |
| 5 | **Plan-level best-of-N with a local judge.** The cheap model proposes N next-step batches. A local scorer (consistency, validator, element-selector agreement) picks one. N executions are never run on a real desktop. | Success, about +5 points | Agent S3: +5.1 points from best-of-10 [OSW] | Planning costs N cheap calls. Gains at plan level are unproven. |
| 6 | **Muscle memory, generalised.** Verified recipes, parameterised by slot (file name, cell, text), replayed with no model call. | Model calls per repeated task → 0 | ADR 0019 (exact replay) | Matching templates safely. |
| 7 | **Distill our own small text planner.** Fine-tune a small open model on frontier trajectories over *our* text observation (candidate 2's output). | Dollars per task, and offline use | Holo3 shows that fine-tuning a 3B-active model on trajectories works [H3] | Needs a GPU budget and owner approval, plus dataset licences. |
| 8 | **Prompt caching and observation diffs.** A stable cached prefix, and later steps that send only what changed (`docs/research/planner-innovation.md` #2). | Input tokens 2× or more | caveman: cost −42.9% largely from cache-write savings [CV] | Provider-specific. |

## Rejected or deferred

- **Compressing the user's task prompt.** Rejected: [CV] reports, citing Adobe, that it makes answers worse. Compress observations and tool output only.
- **The caveman voice for planner replies.** Deferred: replies are already compact JSON, so the gain is small.
- **Best-of-N by running N executions on the user's desktop.** Rejected: side effects. Allowed only in a benchmark VM.

## Order of work (§8 step 3)

1. **Measurement first.** A benchmark path that can produce a real number:
   - WindowsAgentArena, because Windows is a target platform;
   - OSWorld-Verified, for leaderboard comparability. That needs a Linux AT-SPI backend for benchmarking only; agent-desktop's Apache-2.0 Linux adapter is the reference.
   - Report success, steps, tokens, dollars and wall time per task.
   - Runs cost money and need the owner's approval.
2. **Candidate 2 (element selector),** built with hand-set features first and measured on `model_bytes_per_step`. Then train the trees once trajectories exist.
3. **Candidate 1 (cheap executor plus escalation),** once a benchmark number exists to compare against.
4. **Candidates 3, 4, 5, 6 and 8,** each kept only if it moves success per dollar without lowering success.
5. **Candidate 7 (distillation),** after trajectories and a GPU budget exist.

## Invariants

Validation, confirmation, the password rules and evidence-backed outcomes stay fixed (`AGENTS.md` §6, §8). A cheaper path that weakens them is rejected, whatever its score.
