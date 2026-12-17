# Windows 12-hour experiment log

The branch started from `main` at `088cf897dd1ed250411cad5e10c0356a32e061bf` (v1.3.0) and incorporates `origin/devin/windows-v2` through `4e4ea398065546450db9998b8bd992a6f8f74768`.

## Historical reference measurements

These are live measurements made on `devin/windows-v2` before the merge. Their code and benchmark artifacts are now included here, but the runs were not repeated on this branch. Each iteration must record its own same-input control and trial before claiming a win.

### ScreenSpot-Pro Windows

Fireworks `accounts/fireworks/models/qwen4-max`, `reasoning_effort=none`, 2560 px first-stage cap, and 0.26 crop. [Method and run artifacts](https://github.com/Mvkd108/COMPUSEAGENT_NATIVE/blob/4e4ea398065546450db9998b8bd992a6f8f74768/docs/research/screenspot-pro-tiling.md).

| Rows | Mode | Overall | Icon | Text | Median latency |
| ---: | --- | ---: | ---: | ---: | ---: |
| 48 | `zoom_raw` | 39/48 (81.25%) | 12/19 (63.16%) | 27/29 (93.10%) | 3,816.2 ms |
| 48 | `tiles-local` | 43/48 (89.58%) | 15/19 (78.95%) | 28/29 (96.55%) | 9,403.4 ms |
| 100 | `zoom_raw` | 83/100 (83.00%) | 29/43 (67.44%) | 54/57 (94.74%) | 4,457.8 ms |
| 100 | `tiles-local` | 86/100 (86.00%) | 31/43 (72.09%) | 55/57 (96.49%) | 9,244.2 ms |

The 100-row split includes the original 48. Tiling gained one hit and lost one on the 52 added rows, so the larger run did not establish a gain on unseen rows. Tiling was evaluator-only.

### ScreenSpot-v2 full test split

Fireworks `accounts/fireworks/models/qwen4-max`, raw images, `reasoning_effort=none`. [Method and run artifact](https://github.com/Mvkd108/COMPUSEAGENT_NATIVE/blob/4e4ea398065546450db9998b8bd992a6f8f74768/docs/research/screenspot-v2-platforms.md).

| Platform | Hits / rows | Accuracy |
| --- | ---: | ---: |
| Android | 205 / 211 | 97.16% |
| iOS | 232 / 238 | 97.48% |
| macOS | 147 / 147 | 100.00% |
| Web | 501 / 517 | 96.91% |
| Windows | 150 / 159 | 94.34% |
| All | 1,235 / 1,272 | 97.09% |

## Iteration format

- **Hypothesis:** bottleneck or failure mode, evidence, and expected improvement.
- **Sources read:** primary sources and research note.
- **Candidates:** at least two alternatives and why the selected one is worth testing.
- **Before and after:** exact commands, model/settings, split, measured metrics, and artifact paths.
- **Verification:** five gate results and any regressions or unverified behavior.
- **Decision:** kept or reverted, why, and commit SHA if kept.
