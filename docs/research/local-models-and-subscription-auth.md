# Local Tiny Models & Subscription-Backed Planners

Written 2026-12-17. Answers two product questions:
1. How can users run CompuseAgent Native using their existing ChatGPT Plus/Pro or Claude Pro/Max subscriptions legally and safely?
2. How do we train a tiny (2B–3B) local computer-use model so zero-cost local users get high Windows accuracy without paying API fees?

## 1. Open-Source Competitive Signals (Dec 2026)

- **OpenDive** (`@sahilmdkr`, Dec 2026, macOS demo): 2B computer-use model (`Kinglet`) + 29M STT (`Earlybird`, `huggingface.co/sahilmahendrakar/Earlybird-29M`). Proves massive demand (116K+ views in 24h) for fully local Skydive alternatives, while remaining macOS-only with unreleased CU weights/code.
- **Jarhead** (`github.com/Kevin-Liu-01/Jarhead`, MIT License, Dec 2026, macOS-only): Uses a wake word ("jarhead") + `GPT-Live-1` voice frontend, and delegates work to a brain the user already has installed (`Codex`, `Claude Code`, API key, or local model).

## 2. Subscription-Backed Auth: Sanctioned Path vs. Banned Path

### Rejected (Violates Provider ToS & Account-Ban Risk)
- Extracting or proxying consumer OAuth session tokens from `~/.claude/.credentials.json` or `~/.codex/auth.json` to hit undocumented consumer backend endpoints (`chatgpt.com/backend-api/...` or Claude consumer OAuth). Both Anthropic and OpenAI restrict consumer OAuth tokens to their official unmodified applications.

### Adopted (Sanctioned & Safe)
1. **Unmodified Official CLI Subprocess Planners (`--provider claude-cli` and `--provider codex-cli`):**
   - Invokes the user's own locally installed, unmodified `claude` (`claude -p --output-format text`) or `codex` (`codex exec -`) binary, which authenticates through the vendor's official login flow (`claude login` / `codex login`).
   - CompuseAgent never reads, stores, or proxies consumer OAuth credentials.
   - All CompuseAgent local safety invariants remain enforced: every JSON plan returned by the CLI is strictly validated locally before any UIA/input action runs; password and payment-card fields remain hard-blocked.
2. **Reverse MCP Bridge (`compuse mcp serve`):**
   - Exposes CompuseAgent's Windows UIA hands, visual queries, and commitment memory directly to Claude Desktop, Claude Code, and Codex sessions.

## 3. Training a Tiny Local Computer-Use Model (`Compuse-Tiny-3B`)

### Literature Basis (2025–2026)
- **Qwen2.5-VL-3B-Instruct** (Apache-2.0): Strongest sub-4B open VLM backbone with native dynamic resolution and `0..1000` coordinate grounding. Quantizes to ~1.9 GB (`Q4_K_M` GGUF) for fast laptop inference in Ollama / `llama.cpp`.
- **UI-R1 / GUI-R1 (GRPO):** Applying Group Relative Policy Optimization (GRPO) directly on `Qwen2.5-VL-3B` with verifiable rewards (strict JSON format reward `R_fmt` + Gaussian point-in-bbox spatial reward `R_point` + UIA element-ref match `R_ref`) outperforms pure SFT on high-resolution desktop grounding (`ScreenSpot-Pro`) without needing a critic model.
- **UI-TARS-2B:** Demonstrates unified desktop/web action spaces work cleanly at 2B–3B scale when trained on curated action trajectories.

### CompuseAgent Data & Training Flywheel
1. **Stage 0 (Zero-Cost Today):** `--provider ollama --model qwen2.5vl:3b` works out of the box.
2. **Stage 1 (Teacher Distillation + Verified Traces):**
   - Export redacted, verified `committed` recipes from `compuse` (`compuse routines export-jsonl`) + public Apache/MIT grounding data (`OS-Atlas`, `WaveUI`, `ScreenSpot` train splits) + teacher labels from our **94.97% `ScreenSpot-v2` / 81.25% `ScreenSpot-Pro`** `qwen4-max` pipeline.
3. **Stage 2 (LoRA + GRPO Post-Training):**
   - Train `Qwen2.5-VL-3B-Instruct` via Unsloth/TRL GRPO on 1× A100/H100 (or RTX 4090) using three verifiable rewards: `R_fmt` (valid `compuse-agent` JSON plan), `R_point` (`0..1000` box hit), and `R_ref` (correct `eN` UIA ref).
4. **Stage 3 (Eval Gate — `AGENTS.md` §8):**
   - Ship as default local Ollama model only when `scripts/screenspot_eval.py` confirms it clears target accuracy on `ScreenSpot-v2` Windows and `ScreenSpot-Pro` without weakening any safety invariant.
