# ScreenSpot-v2 across platforms

Does the Windows raw-grounding configuration generalize across all 1,272 public test rows?

The [HongxinLi ScreenSpot_v2 dataset card](https://huggingface.co/datasets/HongxinLi/ScreenSpot_v2) describes the test split and its row schema. The dataset revision reported at run time was `7386eb340a78e29c44add97a5958915864e7f3af`. The evaluator groups `forum`, `gitlab`, `shop`, and `tool` as Web, retaining the original source in each row.

| Platform | Hits / total | Accuracy |
| --- | ---: | ---: |
| Android | 205 / 211 | 97.16% |
| iOS | 232 / 238 | 97.48% |
| macOS | 147 / 147 | 100.00% |
| Web | 501 / 517 | 96.91% |
| Windows | 150 / 159 | 94.34% |
| All | 1,235 / 1,272 | 97.09% |

The single live run scored 529/554 icons (95.49%) and 706/718 text targets (98.33%). Six replies did not parse and count as misses. Median end-to-end evaluation latency per row was 2,473.4 ms. The Windows result was one hit below the previously reported 151/159 (94.97%); this run does not identify the cause of that difference.

Run with Fireworks credentials set. This uses raw screenshots, the evaluator's 2560 px longest-side cap, and no reasoning. The live run produced the per-row output; platform aggregation was then applied to those same rows without additional model calls. The row IDs were checked to cover 0 through 1271 exactly once.

```text
python scripts/screenspot_eval.py --dataset screenspot-v2 --source all --limit 1272 --mode raw --model accounts/fireworks/models/qwen4-max --reasoning-effort none --workers 12 --out benchmarks/screenspot-v2-all-qwen4-max-raw.json
```
