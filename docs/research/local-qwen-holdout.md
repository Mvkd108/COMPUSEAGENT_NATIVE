# Local Qwen holdout and visual token budget

## Questions and methods

Does the fixed 5% edge margin preserve full zoom's accuracy at close to raw latency outside Windows? Why did a client cap of 480 px leave Ollama prompt evaluation nearly unchanged, and can lowering the actual vision token budget improve it without losing accuracy?

The holdout uses all 147 macOS ScreenSpot-v2 rows and a simple random sample of 150 from the 966 mobile and web rows. The sample uses Python `random.Random(20261217).sample` without replacement from ascending row IDs; web groups are forum, gitlab, shop, and tool. Run raw, full zoom, and fixed 0.05 edge-gated zoom on each row, rotating the order across rows. The T4 model is Ollama Qwen3-VL-4B-Instruct Q4_K_M with seed 17, temperature 0, explicit relative-1000 `point_2d`, crop 0.26, and a client image cap of 2560 px. Cache image files before timing; repeated prompts/images on the same row can still benefit from model-side caching.

## Sources and candidates

- Ollama 0.40.23, [runner launch and timing code](https://github.com/ollama/ollama/blob/v0.40.23/llm/llama_server.go) and [request options](https://github.com/ollama/ollama/blob/v0.40.23/api/types.go). `imageTokenServerArgs` adds `--image-min-tokens 1024` for Qwen-VL. No image token override is exposed in the inspected request options. Native `prompt_eval_count` includes cached and newly evaluated tokens when both are available; it is not an image-only count.
- llama.cpp b13269, [Qwen3-VL image preprocessor](https://github.com/ggml-org/llama.cpp/blob/b13269/tools/mtmd/mtmd-image.cpp), [model configuration](https://github.com/ggml-org/llama.cpp/blob/b13269/tools/mtmd/mtmd-model.cpp), and [server arguments](https://github.com/ggml-org/llama.cpp/blob/b13269/tools/server/README.md). The Qwen3-VL preprocessor varies dimensions with aspect ratio, rounding to the patch/merge stride and expanding inputs below the minimum pixel budget. The model configuration warns about grounding accuracy below 1,024 visual tokens. Ollama's version-pinned source archive declares llama.cpp b13269.

Compare the regular Ollama API's prompt counts at several client caps, then screen direct llama-server settings using the same checkpoint and projector. Rank capping large images at 1,024 first: it preserves the minimum but can reduce work on unusually large images. Rank a lower minimum second: it can address the common near-floor cases but risks the grounding loss that the upstream warning predicts. Keep no undersized configuration based only on token counts.

## Holdout results

| Split | Arm | Hits | Median ms | Mean ms | Calls |
| --- | --- | ---: | ---: | ---: | ---: |
| macOS | Raw | 130/147 | 939.8 | 1,470.2 | 147 |
| macOS | Full zoom | 125/147 | 2,546.2 | 3,052.6 | 294 |
| macOS | Edge-gated | 131/147 | 1,324.0 | 1,816.3 | 181 |
| Web/mobile | Raw | 126/150 | 1,182.4 | 1,928.6 | 150 |
| Web/mobile | Full zoom | 128/150 | 2,912.0 | 3,697.8 | 299 |
| Web/mobile | Edge-gated | 127/150 | 1,557.0 | 2,172.4 | 164 |

The sample contains 36 iOS, 32 Android, 39 shop, 18 tool, 14 forum, and 11 GitLab rows. The gate activated on 34/147 macOS rows and 14/150 web/mobile rows. The macOS arm exceeded full zoom, which itself lost five hits relative to raw, but cost 1.409× raw median latency. Web/mobile was one hit short of full zoom and cost 1.317× raw median latency. The fixed margin did not meet the Windows qualification bar on either holdout. Keep raw as the recommendation for general local use; the existing edge gate stays opt-in. No retuning. Trials are in `.artifacts/12h/edge-holdout-{macos,web-mobile}.jsonl` with reproducible row selection in `.artifacts/12h/edge-holdout.py`.

## Ollama token measurements

Run native chat on the same 12 Windows rows at each cap with the same text and recording `prompt_eval_count`. This is a diagnostic subset, not a new benchmark score.

| Client cap | Hits | Median prompt tokens | Median prompt eval ms | Median request ms |
| ---: | ---: | ---: | ---: | ---: |
| 2,560 px | 12/12 | 1,111 | 1,074.5 | 1,498.6 |
| 960 px | 11/12 | 1,111 | 15.8 | 490.8 |
| 480 px | 10/12 | 1,111 | 1,075.7 | 1,478.9 |
| 240 px | 9/12 | 1,111 | 1,067.5 | 1,465.3 |

On 11/12 rows the total token count matched across all four caps. The one 1920×1080 input went from 2,119 at the highest cap to near the floor after resizing. The 960 px arm reused unchanged 960×540 inputs immediately after the 2560 px arm; its low prompt evaluation time is consistent with reuse, not evidence of a smaller token count or a general win. Actual Ollama launch logs confirm the 1,024-token floor; image decode logs show batches of 512 + 512 + 8 visual tokens near the floor. Thus Ollama resizes dynamically rather than always to one size, but most inputs in this probe were enlarged to essentially the same visual token budget. Sending fewer pixels can lose detail without buying less prompt computation. Artifacts: `.artifacts/12h/image-tokens-ollama-*.jsonl`.

## Direct llama-server token controls

Ran the installed standalone server against the same model and projector with the CUDA backend DLL and its dependencies on the runner's library path. The first launches omitted the CUDA backend and did not produce a usable comparison. The completed probe used input rows 0, 5, …, 155 by position within the Windows split, explicit point format, seed 17, temperature 0, and prompt caching disabled. Each arm used a separate server and ran sequentially. Here the token count is `usage.prompt_tokens` and the timing is the server's `timings.prompt_ms`; compare arms within this table, not across APIs.

| Arm | Client cap | Min / max image token settings | Hits | Median prompt tokens | Median prompt ms | Median request ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Control | 2,560 px | 1,024 / 2,116 | 29/32 | 1,115 | 1,178.8 | 1,645.1 |
| Lower ceiling | 2,560 px | 1,024 / 1,024 | 29/32 | 1,113 | 1,153.1 | 1,563.2 |
| Lower floor and client cap | 480 px | 512 / 2,116 | 28/32 | 608 | 584.9 | 913.8 |

The 1,024 ceiling reduced total tokens on five rows (including two from 2,121 to 1,089) and preserved every per-row hit outcome. The median wall saving was about 5% in a single small screen, not enough to qualify a replacement for Ollama. The lower floor combined with a 480 px client cap nearly halved prompt time and saved 44% median wall but lost two hits and recovered one. This arm tests the combined configuration, not the lower floor in isolation. Neither met the prior accuracy and speed target, so no lower budget is recommended or retained. Artifacts: `.artifacts/12h/image-token-probe.py`, `.artifacts/12h/image-tokens-{control,ceiling,floor}-*.jsonl`, and `.artifacts/12h/image-tokens-runner-*.log`.
