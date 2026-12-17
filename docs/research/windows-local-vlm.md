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
