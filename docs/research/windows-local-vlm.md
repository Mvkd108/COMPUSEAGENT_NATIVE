# Local Windows vision on Tesla T4

Can a permissively licensed 2B–4B vision model serve ScreenSpot-v2 grounding locally on this Windows host?

- [Qwen2.5-VL-3B-Instruct license](https://huggingface.co/Qwen/Qwen2.5-VL-3B-Instruct/blob/66285546d2b821cf421d4f5eb2576359d3770cd3/LICENSE), Alibaba Cloud, September 2024: noncommercial research terms. Not selected.
- [UI-TARS-2B-SFT model card](https://huggingface.co/ByteDance-Seed/UI-TARS-2B-SFT/blob/f366a1db3e7f29635f5b236d6a71dea367a0a700/README.md), ByteDance Seed: Apache-2.0. The checkpoint identifies itself as Qwen2-VL; local runtime compatibility remains unverified.
- [Qwen3-VL-4B-Instruct model card](https://huggingface.co/Qwen/Qwen3-VL-4B-Instruct/blob/ebb281ec70b05090aa6165b016eac8ec08e71b17/README.md), Qwen: Apache-2.0. [Ollama's instruct tag](https://ollama.com/library/qwen3-vl:4b-instruct) exposes an Apache-2.0 Q4_K_M vision package. Selected first because it has a directly pullable Ollama package.

Portable Ollama 0.40.23 reported CUDA on the Tesla T4 and the runner offloaded 37/37 layers. Cold image requests exhausted the client's 60-second deadline during model loading. A separate preload completed, but the first vision request afterward also exceeded 60 seconds. A later three-row raw smoke completed at 2/3 hits with a 3,668.8 ms median including client overhead. This is not a Windows-split result or evidence of sub-second latency.

The full Windows runs used `qwen3-vl:4b-instruct`, temperature 0, requested seed 42, no reasoning-effort parameter, one worker, a 2560 px image cap, and crop fraction 0.26 for the two-stage run. Artifacts are under `.artifacts/12h/`.

| Mode | Hits | Icons | Text | Parsed | Median | Artifact |
|---|---:|---:|---:|---:|---:|---|
| Raw | 56/159 | 33/63 | 23/96 | 62/159 | 1,643.4 ms | `v2-local-159-raw.json` |
| Two-stage | 58/159 | 35/63 | 23/96 | 61/159 | 1,811.3 ms | `v2-local-159-zoom_raw.json` |

The two-stage run gained two icon hits without losing any raw hits on these same rows, at a higher median latency. Without local repeatability measurements, that does not establish a win. The high parse-miss count motivates testing a shorter prompt with an explicit normalized scale. Parsed replies alone are not evidence of grounding accuracy.

ScreenSpot-v2 provides screenshots and target annotations, not Windows UI Automation trees. A hybrid benchmark needs a separate live Windows fixture with captured trees and independently labeled coordinates. Treating benchmark target annotations as UIA would leak the answers.

## Resolution, prompt and crop trials

The first 32 Windows rows used the same model, temperature, seed, endpoint, and worker count as the full runs. Each trial changed one setting. The smaller image cap reduces image processing; the shorter prompt tests whether schema compliance improves without more decoding; the tighter crop tests whether a larger apparent icon matters more than the surrounding context.

| Mode | Cap | Crop | Prompt | Hits | Parsed | Median |
|---|---:|---:|---|---:|---:|---:|
| Raw control | 2560 | — | Default | 11/32 | 17/32 | 1,588.7 ms |
| Raw resolution trial | 1280 | — | Default | 12/32 | 16/32 | 563.0 ms |
| Raw prompt trial | 2560 | — | Compact, explicit 0..1000 | 13/32 | 17/32 | 1,583.3 ms |
| Two-stage control, first 32 rows of full run | 2560 | 0.26 | Default | 13/32 | 16/32 | 3,022.7 ms |
| Two-stage crop trial | 2560 | 0.16 | Default | 10/32 | 16/32 | 2,988.2 ms |

The compact prompt (`Target: {instruction}` followed by `Center in 0..1000: {"x": X, "y": Y} only.`) did not increase the parse rate; the two-hit change does not establish an accuracy win. The narrower crop lost three icon hits versus the control subset, with no parse improvement. Neither was retained. The 1280 px cap was 2.82× faster at the median on this subset with one extra hit, but the full 159-row follow-up scored 56/159 (33/63 icons, 23/96 text), with 61 parsed and 1,556.3 ms median. That is a 5.3% median reduction versus the full raw control, not sub-second or an accuracy gain. The harness exposes `--max-dim` for reproducibility but still defaults to 2560. Artifacts: `.artifacts/12h/v2-local-32-*.json` and `.artifacts/12h/v2-local-159-raw-1280.json`.

The [LM Studio UI-TARS-2B-SFT GGUF card](https://huggingface.co/lmstudio-community/UI-TARS-2B-SFT-GGUF/blob/fdd206461f1a81ea7c5f33abdbc1f8283e9ca0cb/README.md) identifies the Apache-2.0 quantization and its vision projector. Ollama pulled and served `hf.co/lmstudio-community/UI-TARS-2B-SFT-GGUF:Q4_K_M`. A three-row raw smoke using the common coordinate prompt measured 1/3 hits, all three replies parsed, and 3,502.2 ms median (`.artifacts/12h/v2-ui-tars-3-raw.json`). This establishes runtime compatibility, not UI-TARS accuracy on the full Windows split.
