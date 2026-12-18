# Local VLM coordinate formats

Does the low Qwen3-VL text score come from using the wrong coordinate units, or from asking for an incompatible reply shape?

- Qwen's [4B Instruct model card](https://huggingface.co/Qwen/Qwen3-VL-4B-Instruct/blob/ebb281ec70b05090aa6165b016eac8ec08e71b17/README.md) advertises 2D grounding. Its [grounding cookbook](https://github.com/QwenLM/Qwen3-VL/blob/96588727e44c78b25ba03ea03b8e12f7e64fd0da/cookbooks/2d_grounding.ipynb) explicitly switches from Qwen2.5-VL absolute coordinates to Qwen3-VL relative 0–1000 coordinates and uses the `point_2d` array.
- ByteDance's [UI-TARS-2B-SFT card](https://huggingface.co/ByteDance-Seed/UI-TARS-2B-SFT/blob/f366a1db3e7f29635f5b236d6a71dea367a0a700/README.md) identifies the model. The [desktop SDK prompts](https://github.com/bytedance/UI-TARS-desktop/blob/3ac2cb8d946d78d5ff92ad17b318eaafa18c178c/packages/ui-tars/sdk/src/constants.ts) show the `click(start_box=...)` shape. The [SDK screen transform](https://github.com/bytedance/UI-TARS-desktop/blob/3ac2cb8d946d78d5ff92ad17b318eaafa18c178c/packages/ui-tars/sdk/src/utils.ts) takes an already normalized box. A local probe established the raw scale for this checkpoint, independently of that transform: `(967,173)` is outside a 960×540 image in pixels, but dividing by 1000 puts it within the annotated close-button box; `(813,500)` lands inside the solitaire target when divided by 1000 and outside as pixels on the 1920×1080 screenshot. Four of the five replies were bare tuples; one was a wrapped `start_box`. Replies are evaluated as location data, never executed.

## Qwen legacy prompt probe

We sampled five text and five icon rows previously unparsed, so this is deliberate failure diagnosis, not an estimate of the malformed-reply rate. None of the ten replies parsed. The legacy evaluator already divided ordinary numeric 0–1000 points by 1000. Eight of the nine replies with two unambiguous scalars would have landed in the target on that scale. Malformed reply structure, not pixel conversion, explains those misses.

| Row | Type | Target | Raw reply |
|---:|---|---|---|
| 2 | text | view solitaire daily challenges | `{"x": 814, 510]` |
| 3 | text | open the Microsoft store | `{"x": 233, 466}` |
| 4 | text | adjust the style | `{"x": 770, 700}` |
| 19 | text | copy the file | `{"x": 333, 150}` |
| 21 | text | open the sleep mode | `{"x": 135, 695}` |
| 6 | icon | open the download page | `{"x": 899, 52}` |
| 8 | icon | save the file | `{"x": [24, 112], "y": 178}` |
| 11 | icon | choose language for windows | `{"x": 708, 278}` |
| 13 | icon | access the personal account interface | `{"x": 828, 43}` |
| 20 | icon | check the date and time menu | `{"x": 926, 956}` |

The probe artifacts under `.artifacts/12h/` are `qwen-coordinate-probe.json` and `ui-tars-coordinate-probe.json`; both include the normalized target boxes.

Rather than guessing numbers out of malformed JSON or autodetecting units from their size, opt into a coordinate space and give the model its native reply shape. The evaluator rejects nonnumeric or out-of-range points, and pixel replies are scaled using the actual transmitted image dimensions, including for a resized crop. Raw and two-stage modes support the explicit option; existing grid and tiling modes still use the legacy contract.

## Full Windows split

All 159 ScreenSpot-v2 Windows rows ran through Ollama on the Tesla T4, with temperature 0, requested seed 42, one worker, a 2560 px image cap and, for zoom, a 0.26 crop. Raw and two-stage Qwen runs used `point_2d`; UI-TARS used `start_box` or a bare pair, on the same relative scale.

| Model and mode | Hits | Icons | Text | Parsed | Median |
|---|---:|---:|---:|---:|---:|
| Qwen legacy raw | 56/159 | 33/63 | 23/96 | 62/159 | 1,643.4 ms |
| Qwen explicit raw | 137/159 | 50/63 | 87/96 | 157/159 | 1,567.5 ms |
| Qwen legacy zoom | 58/159 | 35/63 | 23/96 | 61/159 | 1,811.3 ms |
| Qwen explicit zoom | 140/159 | 52/63 | 88/96 | 157/159 | 3,062.8 ms |
| UI-TARS explicit raw | 65/159 | 27/63 | 38/96 | 137/159 | 1,220.6 ms |

The Qwen raw change recovered 81 net hits, 64 of them text. This measures the prompting and parsing change together, not an isolated coordinate-scaling effect. Explicit zoom gained five raw misses and lost two raw hits; its three-hit net gain does not establish a repeatable win over explicit raw, and median latency almost doubled. Prefer explicit raw as the starting point for local tuning. This is not an unseen-split validation or a Rust product-path result.

With Ollama running and `OPENAI_API_KEY=ollama` set (a local placeholder), reproduce Qwen raw as follows. Change mode and output name for zoom. For UI-TARS raw use `--model hf.co/lmstudio-community/UI-TARS-2B-SFT-GGUF:Q4_K_M --point-format start-box` and output `.artifacts/12h/ui-tars-point-159-raw.json`.

```text
python scripts/screenspot_eval.py --dataset screenspot-v2 --source windows --limit 159 --mode raw --model qwen3-vl:4b-instruct --point-format point-2d --base-url http://127.0.0.1:11434/v1 --reasoning-effort "" --coord-space relative-1000 --dump-replies --workers 1 --seed 42 --crop-frac 0.26 --out .artifacts/12h/qwen-point-159-raw.json
```

## Seeded repeatability

Each pair matches all 159 row IDs, with temperature 0, a 2560 px cap, and a 0.26 zoom crop. The seeds below are request settings, not a guarantee of deterministic inference.

| Requested seed | Raw hits | Zoom hits | Zoom gains / losses | Raw median | Zoom median |
|---|---:|---:|---:|---:|---:|
| 42, original | 137 | 140 | 5 / 2 | 1,567.5 ms | 3,062.8 ms |
| 42, repeat | 138 | 140 | 4 / 2 | 1,574.3 ms | 3,225.7 ms |
| 17 | 138 | 140 | 4 / 2 | 1,630.2 ms | 3,170.0 ms |
| 73 | 138 | 140 | 4 / 2 | 1,619.2 ms | 3,113.0 ms |

All runs parsed 157 replies. Every repeat gained one net icon hit and one net text hit with zoom. This exceeded the one-hit raw range and zero-hit zoom range observed on these rows, but there is no independent local holdout here. The original +3 fell to +2 on each repeat, and zoom latency remained roughly twice raw. Keep raw as the local evaluator control; do not promote zoom.

Paired artifacts are `.artifacts/12h/qwen-repeat-{17,73}-{raw,zoom_raw}.json`. The seed-42 repeat pair is `.artifacts/12h/qwen-point-159-raw-2560-repeat.json` and `.artifacts/12h/qwen-repeat-42-zoom_raw.json`. Reproduce by varying `--mode`, `--seed` and `--out` in the command above.
