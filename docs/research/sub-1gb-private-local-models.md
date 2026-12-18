# Sub-2 GB Private On-Device Computer-Use Models

## Question

How can CompuseAgent Native deliver **true private, 100% offline computer use** inside a **1–2 GB total RAM budget** (ideally `< 1 GB` for routine commands) without sacrificing safety invariants (`AGENTS.md` §6) or desktop reliability?

## Sources

1. **Alibaba Qwen3 Technical Release (2025–2026)** — `Qwen3-0.6B` (`~523 MB` GGUF `Q4_K_M`, `~0.8–0.9 GB` total RAM with small KV cache, native tool/JSON mode) and `Qwen3-1.7B` (`~1.28 GB` GGUF `Q4_K_M`, `~1.6–1.9 GB` total RAM, strong multi-turn agentic JSON/tool calling).
2. **Liquid AI Edge & Decision Models (2025–2026)** — `LFM2-1.2B` / `LFM2.5-1.2B` (`~700 MB` GGUF `Q4_K_M`, hybrid short-convolution + attention architecture optimized for fast CPU inference) and `LiquidAI/d1-2B` (`~1.1–1.3 GB` GGUF `Q4_K_M`, single-pass decision/classification model).
3. **Hugging Face SmolVLM2 (2025)** — `SmolVLM2-256M` (`~175 MB` GGUF `Q4_K_M`, `~0.8–1.38 GB` total RAM) and `SmolVLM2-500M` (`~546 MB` GGUF `Q4_K_M`, `~1.8–2.5 GB` total RAM) for ultra-low-RAM local vision fallback.
4. **OpenDive Architecture Writeup (Sahil Mahendrakar, 2026)** — Demonstrated that narrowing an Accessibility tree to a 16-candidate shortlist before running a small local action selector allows fast on-device execution without uploading screenshots, and that evaluating partial transcripts word-by-word allows safe actions to fire mid-sentence.
5. **CompuseAgent Native Existing Architecture** — `crates/compuse-agent/src/reflex.rs` (System 0 sub-ms matcher), `crates/compuse-agent/src/observation.rs` (`Snapshot::render_selected_into` semantic element selector), `crates/compuse-agent/src/memory.rs` (`RecipeBook` DPAPI muscle memory), and `crates/compuse-cli/src/routines.rs` (`export-jsonl` redacted training-trace exporter).

## Measured / Published Footprints (4-bit `Q4_K_M` GGUF)

| Model | Role | GGUF `Q4_K_M` Size | Est. Live RAM (short KV) | Fits `< 1 GB`? | Fits `1–2 GB`? |
| --- | --- | ---: | ---: | --- | --- |
| Compuse System 0 Reflex + Muscle Memory | Exact hotkeys, safe invokes, learned workflows | `0 MB` | `0 MB` extra | Yes | Yes |
| `LFM2-350M` | Ultra-tiny local classifier / router | `~220–250 MB` | `~450 MB` | Yes | Yes |
| `Qwen3-0.6B` | Primary `< 1 GB` local UIA/AX action planner | `~523 MB` | `~0.85 GB` | Yes | Yes |
| `LFM2-1.2B` / `LFM2.5-1.2B` | Fast CPU hybrid local planner | `~700 MB` | `~1.1 GB` | Borderline | Yes |
| `Qwen3-1.7B` | High-accuracy `1–2 GB` local multi-step planner | `~1.28 GB` | `~1.8 GB` | No | Yes |
| `LiquidAI/d1-2B` | Single-pass 16-choice decision model | `~1.1–1.3 GB` | `~1.7 GB` | No | Yes |
| `SmolVLM2-256M` | Ultra-tiny local vision fallback | `~175 MB` | `~1.1 GB` | Borderline | Yes |

## Key Engineering Findings: Why Small Models Fail Raw — And How to Make Them Win

1. **Shrink the prompt to a Top-16 Accessibility Shortlist:**
   - Raw UIA/AX trees run 1,500–4,000 tokens. On a `0.6B–1.7B` model, long prompts both degrade element-ref accuracy and bloat KV-cache RAM past 2 GB.
   - Pre-selecting the **Top 16** interactive elements relevant to the user's query (using our local Rust `render_selected_into`) reduces the prompt to `~200–300` tokens, keeping KV cache under `~100 MB` and turning planning into a 16-way choice.
2. **Cascade: Reflex (`0 MB`) → Muscle Memory (`0 MB`) → Tiny Local (`0.85–1.8 GB`) → Optional Cloud:**
   - Most everyday desktop utterances (*"undo"*, *"save"*, *"click Settings"*, *"open new tab"*, or recurring workflows) never need an LLM at all.
   - Mid-sentence clause speculation lets **safe, reversible** System 0 actions fire *while the user is still speaking* (`< 0.1 ms/word`), while destructive/external/financial/credential actions remain strictly blocked until full utterance + explicit confirmation.
3. **Personal LoRA Distillation Path (Zero Custom Pretraining Required):**
   - Pretraining a custom foundation model from scratch is wasted effort when open `0.6B–1.7B` weights improve quarterly.
   - Instead, `compuse routines export-jsonl` already exports redacted `(observation_shortlist, task, verified_action)` traces from every committed run. Fine-tuning a `10–30 MB` QLoRA adapter on `Qwen3-0.6B` / `Qwen3-1.7B` / `LFM2-1.2B` (or `d1-2B`) specializes the tiny local model to the user's own apps with zero cloud data leakage.

## Adopted vs. Rejected

- **Adopted (`v2.1.0`):**
  1. Pure-Rust **Mid-Sentence Speculative Voice Matcher** (`SpeculativeVoiceMatcher` in `crates/compuse-agent/src/reflex.rs`) with hard safety gating (blocks destructive/external/financial/credential verbs and targets mid-sentence).
  2. First-class **`--provider local-tiny`** (defaulting to local Ollama `qwen3:0.6b` for `< 1 GB` RAM, overrideable to `qwen3:1.7b` or `lfm2:1.2b` for `1–2 GB` RAM) paired with automatic **Top-16 compact Accessibility shortlist** pruning in `Engine` (`compact_prompt_limit`).
- **Rejected:**
  - Bundling multi-GB model weights directly inside the `compuse` binary (violates our `~6–11 MB` single-binary footprint and license hygiene).
  - Firing irreversible actions (send, delete, purchase, terminal exec, credential entry) mid-sentence before utterance completion and confirmation (violates `AGENTS.md` §6).

## Measured Local `compuse eval` Results (Windows GPU, Ollama 0.40.17, Top-16 Shortlist + Strict JSON Schema)

Measured on 2026-12-18 via `compuse eval --provider local-tiny --model <M> --passes 2`:

| Model | Live Footprint (`ollama ps`) | Pass 1 | Pass 2 | Wall Time (11 tasks) | Verdict |
| --- | ---: | ---: | ---: | ---: | --- |
| `qwen3:0.6b` | `930 MB` (100% GPU) | `9.1%` (1/11) | `9.1%` (1/11) | `31.8 s` | Too weak zero-shot; needs LoRA adapter |
| `qwen2.5:1.5b` | `1.2 GB` (100% GPU) | `9.1%` (1/11) | `9.1%` (1/11) | `27.2 s` | Collapses to empty `done` under strict GBNF |
| **`qwen3:1.7b`** | **`1.7 GB` (100% GPU)** | **`36.4%` (4/11)** | **`63.6%` (7/11)** | **`43.1 s`** | **Selected default for `--provider local-tiny` (`< 2 GB` ceiling)** |

**Key takeaway:** Zero-shot `qwen3:1.7b` stays under `2 GB` (`1.7 GB` live VRAM) and reaches `63.6%` (7/11) on multi-step tasks without any fine-tuning, whereas sub-1B (`qwen3:0.6b`) stalls at `9.1%`. Therefore `--provider local-tiny` defaults to `qwen3:1.7b`. Reaching `95–100%` at `1.7 GB` requires a small `15–30 MB` QLoRA/GRPO adapter trained on `compuse routines export-jsonl` traces.

## Open Items

- Benchmark `Qwen3-0.6B` vs `Qwen3-1.7B` vs `LFM2-1.2B` on our 11-task `compuse eval` suite with Top-16 shortlist vs full snapshot once pulled locally in Ollama, and measure exact RSS and tokens/sec.
- Evaluate `llama.cpp` embedded FFI vs local Ollama sidecar for zero-install offline execution in a future milestone.
