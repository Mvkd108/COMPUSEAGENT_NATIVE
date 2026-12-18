# ADR 0037: Mid-Sentence Speculative Reflexes and Sub-2 GB Local-Tiny Mode

- **Status:** Accepted
- **Date:** 2026-12-18
- **Research:** `docs/research/sub-1gb-private-local-models.md`

## Context

CompuseAgent Native `v2.0.0` achieves strong cross-platform desktop accuracy with cloud models and zero-call replay for repeated tasks, but two gaps remained for instant, 100% private daily use:

1. **Voice latency on simple commands:** Waiting for end-of-utterance silence + a full planner round-trip adds 1–3 seconds even for simple reversible actions (*"refresh and click Settings"*).
2. **True `< 1–2 GB` private offline execution:** Passing full Accessibility snapshots (1,500–4,000 tokens) to tiny `0.6B–1.7B` local models degrades JSON accuracy and inflates KV-cache memory.

## Decision

1. **Mid-Sentence Speculative Reflex Matcher (`crates/compuse-agent/src/reflex.rs`):**
   - Add `SpeculativeVoiceMatcher`, a pure-Rust stateful matcher that ingests incremental partial transcripts word-by-word, splits completed clauses (`and`, `then`, `,`, `after that`), and emits a verified `ReflexMatch` for safe System 0 actions in `< 0.1 ms/word`.
   - Enforce a strict safety invariant (`AGENTS.md` §6): destructive, external, financial, and credential phrases or targets (e.g., `delete`, `remove`, `send`, `pay`, `buy`, `submit`, `password`, `sign in`) are **never** speculatively matched mid-sentence.
   - Deduplicate fired clauses so each completed clause executes at most once.
2. **First-Class Sub-2 GB Local Mode (`--provider local-tiny` + Top-16 Shortlist):**
   - Add `local-tiny` to `crates/compuse-cli/src/providers.rs`, targeting local Ollama (`http://localhost:11434/v1`) with `qwen3:0.6b` by default (`~523 MB` GGUF, `< 1 GB` RAM; overrideable with `--model qwen3:1.7b` or `--model lfm2:1.2b` within `1–2 GB` RAM).
   - Add `Engine::with_compact_shortlist(usize)` in `crates/compuse-agent/src/engine.rs` so `local-tiny` automatically prunes each Accessibility observation to the **Top 16** query-relevant interactive elements via `Snapshot::render_selected_into`, keeping prompts under `~300` tokens and KV cache tiny.

## Alternatives Considered

- **Conventional option:** Wait for full utterance end-of-speech and send the full UIA/AX tree to a 7B+ local model (`~5–8 GB` RAM) or cloud model. Rejected because it misses the `1–2 GB` RAM budget and adds 1–3 s latency on routine commands.
- **Innovation candidate A (adopted):** Pure-Rust `< 0.1 ms/word` speculative clause matcher + Top-16 Accessibility shortlist feeding `0.6B–1.7B` Q4 local models (`< 1–2 GB` RAM), with optional `--fallback-provider` cloud escalation.
- **Innovation candidate B (deferred):** Bundling a custom 29M streaming STT + 23M MiniLM gate + 1.9B LoRA binary directly inside `compuse`. Deferred because it bloats the `~6 MB` binary by `> 1 GB`; keeping weights external via Ollama/llama.cpp preserves our lightweight binary and allows swapping newer tiny open models immediately.

## Consequences

- Zero new crates or binary size bloat.
- All `AGENTS.md` §6 safety invariants remain intact: speculative reflexes never touch password fields or irreversible controls, and every action still passes through `Engine` validation and evidence verification.
- Users get instant mid-sentence reflexes on Windows, macOS, and Linux, and a 1-flag `< 1–2 GB` private local mode (`--provider local-tiny`).
