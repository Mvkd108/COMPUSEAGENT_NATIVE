# 0013. OpenAI-compatible planner for open and hosted models

- Status: Accepted
- Date: 2026-12-03
- Governs: `crates/compuse-openai`, `compuse_agent::plan_schema`, `crates/compuse-testkit`
- Research: `docs/research/open-model-planner.md`

## Decision

Add `OpenAiCompatiblePlanner` over the chat-completions API, with presets for OpenAI, DeepSeek, vLLM, and Ollama. Structured output uses `json_schema` where it is documented and JSON mode otherwise. The plan schema moves into `compuse-agent`, so every provider sends the same contract. The local mock HTTP server moves into `compuse-testkit`, which both planners' tests use.

## Innovation (§8)

- **Conventional:** a single provider.
- **Adopted:** any OpenAI-compatible endpoint, which includes fully local models. Local models mean zero model cost per step and no screen data leaving the machine.
- **Proposed, not built:** routing each step to the cheapest model that meets the task's measured `success_rate`. This waits for live evaluation data.

## Alternatives considered

- **A crate per provider.** Rejected: the four documented APIs differ only in output mode, token-field name, base URL, and key.
- **Plain-text prompting without `response_format`.** Rejected: structured output is documented for every target, and it lowers rejections.
