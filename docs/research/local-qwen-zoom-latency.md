# Local Qwen zoom latency

Can a cheaper or selective second pass preserve the two-hit zoom gain on 159 ScreenSpot-v2 Windows rows, or can raw inference preserve accuracy at half its latency?

- Ollama, [Chat API](https://docs.ollama.com/api/chat) and [OpenAI compatibility](https://docs.ollama.com/api/openai-compatibility), live documentation accessed December 2026. Native chat reports load, prompt evaluation and generation time in nanoseconds and accepts `keep_alive` and `options.num_predict`. The compatibility endpoint accepts `seed` and `max_tokens`. These are ceilings, not fixed generation lengths.
- Qwen Team, [Qwen3-VL grounding cookbook](https://github.com/QwenLM/Qwen3-VL/blob/96588727e44c78b25ba03ea03b8e12f7e64fd0da/cookbooks/2d_grounding.ipynb), pinned revision. Keep the explicit `point_2d` and relative 0–1000 coordinate contract. Do not reinterpret invalid outputs as coordinates.

The conventional second pass uses a 0.26 crop, upscales it twice, and sends another request. Rank a stage-2-only resolution cap first: it leaves the coarse result and crop mapping untouched, but cannot eliminate the request. Sweep tighter and wider crops to see whether resolution and coverage have different effects. Rank selective zoom next: replay a fixed geometric gate on saved coarse points and refinement replies to estimate call rates and score before paying for another run. A point near an image edge is measurable from the reply; target density is not supplied by ScreenSpot and must not be inferred from the ground-truth box. A malformed point is not itself a usable crop center. Rank prompt and output caps next: shortening a normally short JSON response may save little, and a token cap can truncate a valid reply. A substantially smaller raw image tests the likely dominant image-processing cost.

## Screening on the Tesla T4

Ollama 0.40.23, Qwen3-VL-4B-Instruct Q4_K_M, temperature 0, requested seed 17. Use every fifth row from the sorted 159-row Windows split, one worker, and the explicit point format. This sequential 32-row screening run is not an independent validation split. Resize only the stage-2 request in the crop sweep; leave full-screen resolution capped at 2560 px. The small raw arm caps the full screen at 640 px. Both compact arms use the same shorter system instruction and 24-token output cap.

| 32-row arm | Hits | Median row ms | Median stage-2 request ms |
| --- | ---: | ---: | ---: |
| Raw | 28 | 1,629.0 | — |
| Zoom control, 0.26 | 29 | 3,187.4 | 1,533.0 |
| Zoom 0.26, 256 px stage 2 | 28 | 2,302.5 | 1,517.5 |
| Zoom 0.18, 256 px stage 2 | 28 | 3,132.0 | 1,511.0 |
| Zoom 0.36, 384 px stage 2 | 27 | 3,170.9 | 1,526.3 |
| Compact raw | 29 | 1,596.4 | — |
| Compact raw, 640 px | 28 | 1,588.9 | — |

A hosted-model-style 2048-token ceiling did not force a long generation: the existing full raw seed-17 run used a median 17 completion tokens, with only 3/159 above 24. The compact prompt lowered the screening median from 17 to 16. Separate native API probes on one repeated image confirmed that `num_predict` limits generation (4/64 token caps both ended with `done_reason=length`). With a resident model and `keep_alive=15m`, measured load durations were 7.5–12.4 ms. The first request took 27.2 s, of which Ollama attributed 25.9 s to prompt evaluation, not model load. The warm repeat took 1.08 s and prompt evaluation was 16.1 ms on the same image. These probes are not representative benchmark rows and do not quantify a cold model load. See Ollama's [preload and retention documentation](https://docs.ollama.com/faq) for the distinction.

## Selective zoom

Replay saved coarse and refined points with distance to the closest image edge of at most 5%, 10%, 15%, or 20%. Each width yielded the same result on the saved seed 42, 17, and 73 zoom captures: 40/159 gates and 140 hits, 73/159 and 141 hits, 100/159 and 141 hits, or 119/159 and 140 hits respectively. Two malformed coarse replies had no usable crop center. Select the 5% gate for live measurement because it matches the full-zoom score with the fewest calls. It uses only the coarse point, not annotations. Width selection on these rows makes the subsequent seeded repeats a repeatability check, not evidence that the heuristic generalizes.

The live probes used the same row IDs, crop, format, and requested seeds as the saved raw and full-zoom controls. They made the same model calls as the retained evaluator option, but computed the proposed crop before suppressing a non-gated request. The retained evaluator skips that crop as well. Measured latencies belong to the live probes, not to the retained CLI option. The controls were recorded in earlier sessions on the same T4, not interleaved with the candidates.

| Requested seed | Arm | Hits | Model calls | Median ms | Mean ms |
| --- | --- | ---: | ---: | ---: | ---: |
| 17 | Raw | 138/159 | 159 | 1,630.2 | 1,730.1 |
| 17 | Full zoom | 140/159 | 316 | 3,170.0 | 3,264.4 |
| 17 | Edge-gated zoom | 140/159 | 199 | 1,686.8 | 2,105.4 |
| 73 | Raw | 138/159 | 159 | 1,619.2 | 1,714.0 |
| 73 | Full zoom | 140/159 | 316 | 3,113.0 | 3,199.5 |
| 73 | Edge-gated zoom | 140/159 | 199 | 1,716.3 | 2,109.6 |

Keep the opt-in edge gate on the established median latency metric: 1.035× and 1.060× raw while matching zoom's 52/63 icons and 88/96 text in both repeats. It gates 40/159 rows (25.2%). Mean latency is 1.217× and 1.231× raw and does not meet a 1.2× mean budget. No default changes. The crop and compact-prompt arms did not qualify.

Reproduce with the existing explicit raw/zoom command in [the coordinate-format research](local-vlm-coordinate-formats.md) using `--mode zoom_raw --crop-frac 0.26 --zoom-edge-margin 0.05` and seeds 17 and 73. Artifacts: `.artifacts/12h/local-zoom-{screen-17-*,full-{17,73}-zoomedge}.json` and the paired controls `.artifacts/12h/qwen-repeat-{17,73}-{raw,zoom_raw}.json`. The screening probe's dumped dimensions are recorded before its additional request-size cap; the probe source records the actual cap.

Next bottleneck: the remaining first pass. Median first-request time in the gated arms was 1,615.1 and 1,611.4 ms; another crop change cannot improve the 119 rows that never make a second call. Profile native prompt evaluation and generation across distinct images before trying more output caps or reducing screen resolution further.
