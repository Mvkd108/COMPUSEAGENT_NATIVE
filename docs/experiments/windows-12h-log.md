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

## Track 1 — Grid coverage and candidate context

**Hypothesis and sources:** Nine of twelve icon misses in the previous tiled 100-row run started outside the target at the coarse stage. [Research note](../research/screenspot-pro-100-hill-climb.md) covers Section 4 and Algorithm 1 of ScreenSpot-Pro and two experiments: `tiles-grid` adds upper and lower crops; `tiles-board` widens the reranker closeups from 132 to 200 px on the same board.

**Reproduction:** In the command below substitute `0` for `OFFSET` and each of `zoom_raw`, `tiles-local`, `tiles-grid`, and `tiles-board` for `MODE`; use offset `100` for the two control modes only. The two trial modes were temporary and are no longer available. All runs used the original chooser behavior, the same Windows VM, and default 2560 px cap.

```text
python scripts/screenspot_eval.py --dataset screenspot-pro --source windows --limit 100 --offset OFFSET --mode MODE --model accounts/fireworks/models/qwen4-max --reasoning-effort none --crop-frac 0.26 --workers 6 --out .artifacts/12h/pro-OFFSET-MODE.json
```

| Offset | Mode | Overall | Icon | Text | Median latency |
| ---: | --- | ---: | ---: | ---: | ---: |
| 0 | `zoom_raw` | 82/100 | 27/43 (62.79%) | 55/57 | 4,334.9 ms |
| 0 | `tiles-local` | 85/100 | 30/43 (69.77%) | 55/57 | 10,064.1 ms |
| 0 | `tiles-grid` | 84/100 | 28/43 (65.12%) | 56/57 | 13,509.5 ms |
| 0 | `tiles-board` | 83/100 | 27/43 (62.79%) | 56/57 | 9,640.8 ms |
| 100 | `zoom_raw` | 84/100 | 30/39 (76.92%) | 54/61 | 3,818.7 ms |
| 100 | `tiles-local` | 84/100 | 29/39 (74.36%) | 55/61 | 9,857.8 ms |

**Verification and decision:** The prototype passed its nine evaluator tests and comment lint. Both candidates were reverted on development accuracy, before validation or product qualification. The offset-100 control contains no image URLs shared with offset 0; it shows no overall benefit from the existing tiles and a one-hit icon regression. Neither candidate met the 88% overall / 78% icon development target. No Rust changes or product-path measurements.

## Track 1 — Explicit chooser rejection

**Hypothesis and sources:** The evaluator's candidate-board prompt defines `{"choice": 0}` as “none is correct.” The old parser treated that exactly like an unparseable reply and returned candidate one. Keep the fallback for an unparseable reply, but return no prediction for a parsed zero. This implements the existing prompt contract rather than a new accuracy heuristic.

**Reproduction:** Use the previous command with `--mode tiles-local`, setting `OFFSET` and `--limit` to the values in the table. The per-row results are in `benchmarks/screenspot-pro-windows-*choice-0.json`.

| Offset | Rows | Overall | Icon | Text | Median latency |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 0 | 48 | 43/48 (89.58%) | 15/19 (78.95%) | 28/29 | 10,037.9 ms |
| 0 | 100 | 84/100 | 28/43 (65.12%) | 56/57 | 8,054.9 ms |
| 100 | 100 | 81/100 | 27/39 (69.23%) | 54/61 | 7,813.9 ms |

**Verification and decision:** Kept as an evaluator correctness fix, not an accuracy win. The new test distinguishes explicit zero from an unparseable response. Four held-out rows had no final prediction. These are independent live runs; the measured deltas cannot be attributed solely to the parser change, and the historical tables remain labeled as such. The corrected mode still misses the development target and trails the held-out single-crop control. No Rust port.

## Track 1 — Seeded control repeatability

**Hypothesis and sources:** [Fireworks sampling parameters and repeatability protocol](../research/screenspot-pro-repeatability.md). Compare the existing zero-temperature protocol with adding a fixed seed. A live image request accepted the additional seed; this does not imply determinism.

```text
python scripts/screenspot_eval.py --dataset screenspot-pro --source windows --limit 100 --offset 0 --mode zoom_raw --model accounts/fireworks/models/qwen4-max --reasoning-effort none --crop-frac 0.26 --workers 6 --seed 42 --out .artifacts/12h/pro-noise-RUN.json
```

| Repeat | Overall | Icon | Text | Median latency |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 85/100 | 30/43 | 55/57 | 4,021.6 ms |
| 2 | 84/100 | 28/43 | 56/57 | 3,952.3 ms |
| 3 | 82/100 | 27/43 | 55/57 | 4,114.9 ms |

**Verification and decision:** Overall and icon both spanned three hits; sample standard deviation was 1.53 hits for each. A 1–3 hit change is not enough to retain a candidate. Keep the optional seed control for reproducibility, not as an accuracy claim. The next candidate must beat the control by more than the measured variation on both disjoint splits.
