# Open-model planner: the OpenAI-compatible chat API

Researched 2026-12-03 for `crates/compuse-openai` (ADR 0013).

## Question

How can one planner drive DeepSeek, Qwen, and other open or hosted models, and still get a strict JSON plan back?

## Sources (opened 2026-12-03)

| Ref | Source |
| --- | --- |
| [OpenAI] | OpenAI. *Create chat completion* API reference. https://developers.openai.com/api/reference/resources/chat/subresources/completions/methods/create (the first ~40k characters read verbatim; response fields from an extracted summary, marked **[extracted]**) |
| [vLLM] | vLLM. *Structured Outputs* (latest). https://docs.vllm.ai/en/latest/features/structured_outputs.html |
| [Ollama] | Ollama. *OpenAI compatibility*. https://docs.ollama.com/api/openai-compatibility |
| [DeepSeek] | DeepSeek. *JSON Output* guide and API home page. https://api-docs.deepseek.com/guides/json_mode, https://api-docs.deepseek.com/ |

## Findings

- **[OpenAI]:**
  - `POST /chat/completions`, with `messages` roles `system`, `developer`, `user`, `assistant`, and `tool`.
  - `response_format` is either `{"type":"json_schema","json_schema":{name, schema, strict}}` or `{"type":"json_object"}`. JSON mode needs an instruction in a message to produce JSON.
  - `max_tokens` is "deprecated in favor of `max_completion_tokens`".
  - [extracted] Responses carry `choices[0].message.content` and `.refusal`, and `finish_reason` in `stop`, `length`, `tool_calls`, or `content_filter`. Usage reports `prompt_tokens`, `completion_tokens`, and `prompt_tokens_details.cached_tokens`.
  - Auth is `Authorization: Bearer`.
- **[vLLM]:** "Structured outputs are supported by default in the OpenAI-Compatible Server". Its example sends `response_format` of type `json_schema`.
- **[Ollama]:** OpenAI-compatible at `http://localhost:11434/v1`. The API key is "required but ignored". `response_format` and JSON mode are listed as supported. **Unverified:** whether `json_schema` itself is supported. JSON mode is used for Ollama.
- **[DeepSeek]:**
  - Base URL `https://api.deepseek.com`, and the current model names are `deepseek-flash` and `deepseek-v4-pro`.
  - Supports `response_format: {"type":"json_object"}`, and `json_schema` is not documented.
  - "Include the word "json" in the system or user prompt".
  - Content "may contain only spaces" even with `finish_reason` `stop`, so blank content must be handled, for example by retrying.

## Adopted

- One `OpenAiCompatiblePlanner`, with presets:
  - `openai`: JSON schema, `max_completion_tokens`.
  - `deepseek`: JSON mode, `max_tokens`.
  - `vllm`: JSON schema, `max_tokens`, no key.
  - `ollama`: JSON mode, `max_tokens`, placeholder key.
- The JSON schema is shared with the Claude planner (`compuse_agent::plan_schema`). Its variants list every property as required, with `additionalProperties: false`, as strict mode expects.
- In JSON mode the system prompt gains "Respond with json only." to satisfy DeepSeek's rule.
- Blank content is retried. `length` → `Truncated`. `content_filter` or a non-empty `refusal` → `Refused`. Retries and timeouts follow ADR 0011.
- The engine's `parse_plan` stays the authority on every reply.

## Open

- Which open models reach an acceptable `success_rate` on our tasks. This needs live runs on the evaluation suite (ADR 0014).
