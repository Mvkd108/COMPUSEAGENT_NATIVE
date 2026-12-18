# ScreenSpot-Pro icon grounding

Can the evaluator recover small icons without losing text hits on the same 48 Windows rows?

[ScreenSpot-Pro: GUI Grounding for Professional High-Resolution Computer Use](https://arxiv.org/html/2504.07981v1) (Kaixin Li et al., 2025, v1) found that reducing the search area helps high-resolution grounding. The [dataset card](https://huggingface.co/datasets/likaixin/ScreenSpot-Pro) describes the app and icon/text annotations and lists the MIT license. The evaluator uses the Windows annotations in round-robin order across 16 apps; the dataset revision reported at measurement time was `210e78d3844251110bff86c95835ebd37a6930fa`.

The 48-row control missed seven icons. Six were already outside the target at the coarse stage; two Origin targets at the bottom were predicted near the top. One PowerPoint icon was inside its target at the coarse stage and lost by refinement. This suggested widening the search before refining, not just repeating the same crop. These are coordinate observations, not a claim about what the model recognized internally.

| 48-row variant | Overall | Icon | Text | Median (ms) |
| --- | ---: | ---: | ---: | ---: |
| Single crop, `zoom_raw` | 39/48 | 12/19 | 27/29 | 3816.2 |
| Multiple crop scales | 39/48 | 13/19 | 26/29 | 7496.1 |
| Ultrawide-only aspect-aware tiles | 39/48 | 12/19 | 27/29 | 5069.7 |
| Crop prompt voting | 40/48 | 13/19 | 27/29 | 7932.6 |
| Overlapping aspect-aware tiles for all rows | 42/48 | 14/19 | 28/29 | 9447.7 |
| Tiles and crop prompt voting | 42/48 | 14/19 | 28/29 | 12838.2 |
| Tiles, visual choice, unrestricted alternative refinement | 41/48 | 15/19 | 26/29 | 9133.7 |
| Tiles, visual choice, nearby alternative refinement | 43/48 | 15/19 | 28/29 | 9403.4 |

On the 100-row balanced evaluation (six or seven per app), the control had 83/100 overall, 29/43 icon and 54/57 text; the nearby-alternative variant had 86/100 overall, 31/43 icon and 55/57 text. Median latency was 4457.8 ms vs. 9244.2 ms. The 100 rows include the first 48 and are not an independent holdout. On the 52 added rows, the variant gained one hit and lost one hit, so the larger run does not establish a gain on unseen rows. Prompt tokens on the 100 rows increased from 455,308 to 1,030,079.

The measurements above predate the fix for explicit chooser rejection. See the [experiment log](../experiments/windows-12h-log.md#track-1--explicit-chooser-rejection) for the corrected evaluator's reruns. To reproduce the historical setup below, use commit `4e4ea398`. Run from the repository root with Fireworks credentials set; substitute `100` for `48` and `zoom_raw` for `tiles-local` for the corresponding controls and splits. Per-sample outputs are in `benchmarks/screenspot-pro-windows-*.json`.

```text
python scripts/screenspot_eval.py --dataset screenspot-pro --source windows --offset 0 --limit 48 --mode tiles-local --model accounts/fireworks/models/qwen4-max --reasoning-effort none --crop-frac 0.26 --workers 6
```
