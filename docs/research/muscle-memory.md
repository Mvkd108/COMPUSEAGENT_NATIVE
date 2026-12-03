# Muscle memory: reusing verified runs

## Question

When the same task recurs, how can the agent skip the model, and stay safe and correct?

## Sources

- **[AWM]** Z. Z. Wang, J. Mao, D. Fried, G. Neubig. *Agent Workflow Memory*. arXiv:2409.07429v1, 2024. https://arxiv.org/abs/2409.07429
  - The paper induces reusable "workflows" from past tasks, either offline or online. It then "selectively provid[es] workflows to the agent to guide subsequent generations."
  - It reports +24.6% relative success on Mind2Web and +51.1% on WebArena, with fewer steps.
  - Reuse happens through the prompt. The model is still called at every step.
- **[Synapse]** L. Zheng, R. Wang, X. Wang, B. An. *Synapse: Trajectory-as-Exemplar Prompting with Memory for Computer Control*. ICLR 2024, arXiv:2306.07863v3. https://arxiv.org/abs/2306.07863
  - The paper "prompts the LLM with complete trajectories of the abstracted states and actions". The trajectories come from an exemplar memory retrieved by embedding similarity.
  - It reports 99.2% on MiniWoB++, and a 56% relative step-success gain on Mind2Web.
  - Reuse again happens through the prompt.

Both sources were read at the abstract level only. Their full method details are unverified here.

## What we adopt

- **The insight that recurring tasks share routines** [AWM], and that whole trajectories are the useful unit of memory [Synapse].
- **A different mechanism: direct replay.** The planner is skipped entirely while the stored steps still resolve against the live interface. That moves the planner-calls, tokens and plan-latency metrics toward zero for repeats, instead of improving success at constant cost.
  - This follows the §8 question "Could this step disappear?".
  - Replay is not new in software. Macro recorders and RPA tools replay recorded actions. The new part is putting it under the agent's validation, confirmation and verification gates, with model fallback.

## What we reject, for now

- **Embedding-similarity retrieval** [Synapse]. A near match replayed directly could act on the wrong task. Matching is exact on the normalized task text plus the application. Fuzzy matching would only be safe as prompt context, which is a separate later option.
- **Abstracted, parameterized workflows** [AWM]. They need the model to fill parameters, so the model call returns. A later option is to give a stored recipe to the planner as an exemplar when an exact replay does not apply.

## Open

- Whether exact matching hits often enough on real usage. This needs measurement on real sessions.
- Whether `(role, name, occurrence)` is stable enough across application versions. Fallback makes a mismatch cost one model call, not a failure.
