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

### Integer chooser follow-up

The saved per-row outputs have no raw chooser replies, so they cannot rule out partial numeric matches. Commit `e43f4b1` requires a JSON integer label: zero abstains; invalid and out-of-range labels fall back. A regression test covers fractions, exponents, strings, booleans, and fenced integer zero. Reruns use the same seeded command above with `tiles-local` and output names `.artifacts/12h/pro-integer-choice-OFFSET-LIMIT.json`. At offset 0 the 48-row run measured 42/48 overall, 14/19 icon, 28/29 text and 9,699.2 ms median; the 100-row run measured 86/100, 30/43 icon, 56/57 text and 8,396.4 ms median. At offset 100 the 100-row artifact measured 84/100, 29/39 icon, 55/61 text and 8,096.5 ms median. These are fresh runs with a seed added, not an isolated estimate of the parser's impact. No grounding win: on development the result is just one overall hit above the best seeded single-crop control and ties it on icons.

## Track 2 — Native Ollama GPU qualification

**Hypothesis and sources:** [Model licensing and Windows runtime notes](../research/windows-local-vlm.md). Use the directly packaged Qwen3-VL-4B-Instruct Q4_K_M first, rather than importing a UI-TARS-2B-SFT quantization with an unverified vision projector. Qwen2.5-VL-3B-Instruct is restricted to noncommercial research.

```text
python scripts/screenspot_eval.py --dataset screenspot-v2 --source windows --limit 3 --mode raw --model qwen3-vl:4b-instruct --seed 42 --base-url http://127.0.0.1:11434/v1 --reasoning-effort "" --crop-frac 0.26 --workers 1 --out .artifacts/12h/v2-local-3-raw.json
```

**Verification and decision:** Ollama 0.40.23 with CUDA on the T4 offloaded 37/37 layers. Cold image requests hit the 60 s HTTP deadline during model load. After preloading and retrying, the three-row smoke measured 2/3 hits and 3,668.8 ms median latency. The full raw run with the same settings measured 56/159 hits, 33/63 icons, 23/96 text, 62/159 parsed and 1,643.4 ms median (`.artifacts/12h/v2-local-159-raw.json`). The full `zoom_raw` run measured 58/159 hits, 35/63 icons, 23/96 text, 61/159 parsed and 1,811.3 ms median (`.artifacts/12h/v2-local-159-zoom_raw.json`). The two extra hits and higher median latency do not establish a win. The public split contains no UI Automation trees, so a hybrid comparison requires a separate live Windows fixture. No sub-second result.

## Track 3 — Five completed panel turns

**Hypothesis and sources:** The panel could not supply a reference from the fourth or fifth most recent completed turn because it kept only three. Keep five bounded turns in the existing untrusted-context channel instead of extending the cap via a generated summary. The existing conversation cap, explicit app routing, and confirmation path are unchanged.

**Verification and decision:** Kept in `b88490e`. The unit test completes turns out of order, checks unfinished turns are excluded, then verifies eviction after six completed turns. Context capacity rose from three to five completed turns; real follow-up quality and UI behavior were not measured.

## Track 3 — Inline Stop and window restoration

**Hypothesis and sources:** An inline Stop can safely interrupt a blocked run if the child gets a chance to unwind and window restoration does not depend on the child's survival. See [panel Stop research](../research/windows-panel-stop.md) for the Win32 process termination contract and the existing Ctrl+C decision.

**Verification and decision:** Kept in `5f3fd43` and `b021ff1`. Process tests cover Stop before launch, cooperative exit, and a forced stop with a parent-owned drop guard. The parent gives the child two seconds to honor cancellation before forcing termination; this is a configured grace period, not a measured response time. Forced Stop reports indeterminate, not rollback or success. No visual check or live minimized-window restoration test.

## Track 3 — Orb spring and native tooltip

**Hypothesis and sources:** A time-based spring can smooth microphone level without coupling movement to frame delivery, and a native tooltip can explain the gestures without activating the orb. See [orb motion research](../research/windows-orb-motion.md) for the Win32 sources and alternatives.

**Verification and decision:** Kept in `a896891`. A test checks spring convergence and equivalent updates at different frame partitions. The timer interval changed from 33 to 16 ms; delivered frame rate and hover appearance were not measured.

## Track 1 — Icon-aware single-crop zoom

**Hypothesis and sources:** Ask the model to locate the actual glyph rather than a nearby label, then distinguish it from similar glyphs inside one crop. This differs from tiling: it does not enumerate regions or rank candidates. See [icon zoom research](../research/screenspot-pro-icon-zoom.md) for the exact prompts and why a segmentation-based Set-of-Mark overlay was deferred.

**Verification and decision:** The trial scored 82/100 overall and 27/43 icons on dev, versus seeded controls of 82–85 overall and 27–30 icons. On the offset-100 holdout it scored 84/100 overall and 30/39 icons, versus 82–83 overall and 29–30 icons. It did not beat the repeatability threshold on either split. Rejected; no Rust port.

## Track 2 — Local resolution, prompt, crop and UI-TARS

**Hypothesis and sources:** Reduce image preprocessing at 1280 px, make the output schema more prominent with a short prompt, or trade context for larger glyphs in a narrower crop. See [local VLM research](../research/windows-local-vlm.md) for settings, model licenses and all measured rows.

**Verification and decision:** On 32 matched rows, the smaller image cap moved raw median latency from 1,588.7 to 563.0 ms (11 to 12 hits). The full 159-row follow-up did not reproduce the speedup: 1,556.3 versus 1,643.4 ms, both 56/159. The compact prompt did not improve parsing and its two extra hits are not a demonstrated gain; the narrower crop lost three hits. Keep only the evaluator's optional cap for reproducibility, not a new default. Apache-2.0 UI-TARS-2B-SFT ran in Ollama and scored 1/3, all three parsed, 3,502.2 ms median. No full-split UI-TARS or sub-second Qwen result was established.

## Track 3 — Foreground lock review

**Hypothesis and sources:** A background run started while the panel has focus can acquire the foreground lock in the parent, then deny activation from the child. See [panel Stop research](../research/windows-panel-stop.md) for Win32 foreground rules and why the parent guard does not acquire the lock.

**Verification and decision:** Kept in `6339fa8`. The parent still restores window state on forced Stop; direct CLI background runs still attempt the lock. Verified the reachable path in code but did not reproduce a live focus transition.

## Track 2 — Native local-model point formats

**Hypothesis and sources:** Qwen3-VL's documented 0–1000 grid already matched the old conversion, but its native `point_2d` output might avoid the malformed replies produced under the legacy x/y prompt. [Coordinate-format research](../research/local-vlm-coordinate-formats.md) records ten raw Qwen replies with targets and a separate five-row UI-TARS probe verifying its relative scale.

**Verification and decision:** On all 159 Windows rows, Qwen raw rose from 56 to 137 hits (text 23 to 87 of 96), with parsed replies rising from 62 to 157 and median latency moving from 1,643.4 to 1,567.5 ms. Qwen zoom rose from 58 to 140 hits but reached 3,062.8 ms median. UI-TARS raw scored 65/159 at 1,220.6 ms. Keep the opt-in evaluator contract; no new defaults or Rust port. The exact commands and artifact paths are in the research note.

## Track 2 — Resolution cap with Qwen's native point format

**Hypothesis and sources:** Revisit the 1280 px cap now that the [native point prompt](../research/local-vlm-coordinate-formats.md) produces parseable replies. A smaller image could reduce latency, but it might also lose text or icon detail. Repeat the 2560 px raw control before comparing.

**Verification and decision:** On the same 159 rows with seed 42 and one worker, the initial 2560 px run delivered 137 hits at 1,567.5 ms median, the repeat delivered 138 at 1,574.3 ms, and 1280 px delivered 138 at 1,599.9 ms. Both follow-up runs parsed 157 replies and hit 51/63 icons and 87/96 text. Do not change the default: the lower cap matched repeat accuracy but was not faster. Outputs: `.artifacts/12h/qwen-point-159-raw-2560-repeat.json` and `.artifacts/12h/qwen-point-159-raw-1280-trial.json`.

## Track 2 — Live UIA-first local grounding

**Hypothesis and sources:** Prefer a unique exact match in live UIA and use native Qwen points otherwise. [Live fixture research](../research/windows-local-hybrid.md) explains why ScreenSpot-v2 cannot measure UIA, documents the WinForms fixture, and gives the reproduction command.

**Verification and decision:** UIA alone hit 18/36, while vision-only and the hybrid both hit 36/36. The hybrid used 18 model calls instead of 36 and its median selection time was 960.9 ms versus 1,981.7 ms, excluding observation. Keep this as a benchmark fixture, not as an end-to-end task result or product default.

## Track 2 — Paired seeded Qwen raw and zoom repeats

**Hypothesis and sources:** The initial 140 vs. 137 hits might be repeatable. Use the same 159 row IDs and repeat seed 42, then try 17 and 73 with both modes. See the [repeatability table](../research/local-vlm-coordinate-formats.md#seeded-repeatability).

**Verification and decision:** Each repeat scored 138/159 raw and 140/159 zoom. The two-hit edge exceeded the one-hit raw range on this split, but zoom roughly doubled median latency, and there was no independent holdout. Retain explicit raw as the evaluator control. No Rust coordinate port: the fixture measured standalone localization, while the existing Rust Ollama path produces validated task plans. Neither adding a standalone point format nor changing how plans use coordinates was qualified on that path.

## Track 1 — Serial icon close-up

**Hypothesis and sources:** [ScreenSpot-Pro section 4](https://arxiv.org/html/2504.07981v1) progressively crops to remove distractions. Unlike a narrower first crop or a tile search, this prototype used the ordinary full-screen and 0.26 crop predictions, then centered a 0.13 crop on the refined point for icons only and enlarged it 4×. A missing or unparseable third point kept the prior prediction. Independently proposing several full-image points and verifying their crops could recover wrong-region guesses, but would cost more requests; that alternative was not run.

**Verification and decision:** Fireworks Qwen4-Max, temperature 0, requested seed 42, six workers, same row IDs as the repeated controls. Dev scored 83/100 overall and 28/43 icons at 4,105.1 ms median (control range 82–85 overall and 27–30 icons). Offset-100 holdout scored 83/100 and 30/39 icons at 4,304.0 ms (control range 82–83 overall and 29–30 icons). Neither split beat the three-hit threshold. Reverted the prototype. Artifacts: `.artifacts/12h/pro-icon-serial-{0,100}.json`.

## Track 2 — Rust exact-match invoke prototype

**Hypothesis and sources:** [Live UIA fixture](../research/windows-local-hybrid.md) showed exact matching could avoid vision calls. The engine already has an exact-name invoke reflex, but it emits an action key and status that the plan parser rejects. Test correcting that path, preserving validation, confirmation, and UI evidence, with the existing planner and capture fallback unchanged.

**Verification and decision:** With local Qwen3-VL-4B on Calculator direct click probes, the prototype committed 3/3 with zero calls (337.78 ms median), versus 0/3 committed and 12 calls (7,526.64 ms median) for the control. These probes were sequential and did not reset calculator state. The existing five-task WAA suite had no direct exact-name commands, so it did not exercise the fast path: control 1/5 committed, 5.00 mean calls, 12,402.0 ms mean wall; candidate 0/5, 6.60 calls, 16,721.1 ms. These live outcomes do not establish an engine regression or a suite-level win. A generic UI fingerprint change also does not prove a specific requested effect on arbitrary applications. Reverted the prototype; no vision coordinate execution or capture change. Artifacts: `.artifacts/12h/uia-click-{control,candidate}-{5,7,8}.json`, `.artifacts/12h/waa-uia-local-{control,candidate}.json`.

## Windows multi-app qualification recheck

**Hypothesis and sources:** The 1/5 local-model result may reflect a branch regression, a different planner, or starting app state. The historical [qualification procedure](../research/windows-desktop-qualification.md) used Fireworks Qwen4-Max and a temporary recipe book per two-pass run. Its cold pass used 13 planner calls; only its warm pass used zero. The WAA runner and suite are unchanged from `windows-v2`. The runner launches direct `run --mode background` invocations, not the panel path, so panel Stop, five-turn context and panel-owned restoration are not used.

**Verification and decision:** On the same Windows desktop, the current branch with Qwen4-Max initially reached 4/5 cold and 5/5 warm (15 and 2 calls). The only cold miss was Notepad. Before each paired rerun, replaced the classic Notepad editor contents with a synthetic draft distinct from the task target; other app state was not fully reset. The Windows-v2 tip (`4e4ea39`) and current control (`ceb324d`, identical product code to `3014406`) both reached 5/5 cold and 5/5 warm with the original planner. Cold/warm calls were 13/0 and 14/0 respectively; mean engine wall times were 3,150.2/617.0 ms and 3,777.4/620.9 ms. This did not reproduce a branch regression, so no bisect or product fix was warranted. Planner and app-state differences prevent attribution to either factor alone; one cold comparison also does not establish a latency regression. Artifacts: `.artifacts/12h/waa-fireworks-current.json` and `.artifacts/12h/waa-fireworks-reset-{windows-v2,control}.json`.

## Track 2 — Resettable Windows grounding actions

**Hypothesis and sources:** An exact-match UIA invoke can avoid the planner without sacrificing correct task effects. The [WinForms action fixture](../research/windows-grounding-actions.md) measures native exact matches and genuinely drawn targets separately, with an independent activation oracle and a fresh form for every trial.

**Verification and decision:** With local Qwen3-VL-4B, native targets improved from 3/4 exact activations and 0/4 verified commits to 4/4 and 4/4, calls fell from 7 to 0, and median CLI wall fell from 4,329.0 to 165.9 ms. Drawn targets went from 3/4 to 2/4 exact activations with eight calls each and zero verified commits for either binary. Total exact activations tied at 6/8. The drawn-target misses do not establish a regression from the reflex, which does not run for those targets. The combined path did not qualify, and no Rust changes were retained. Artifact: `.artifacts/12h/grounding-actions.json`.

## Track 2 — Expanded exact-name UIA trial

**Hypothesis and sources:** Reapply the narrowly scoped invoke reflex and repeat the [resettable fixture](../research/windows-grounding-actions.md) with eight interleaved rotations, giving 16 trials per path per build. Use the live oracle to test that drawn targets, which cannot match the reflex, preserve activation success.

**Verification and decision:** Native exact activations went from 9/16 to 16/16, verified commits from 0/16 to 16/16, planner calls from 32 to 0, and median CLI wall from 4,901.3 to 181.1 ms. Drawn exact activations went from 16/16 to 11/16, with zero commits in either build, 35 versus 33 calls, and median CLI wall of 4,036.3 versus 5,189.1 ms. The five paired losses and zero paired gains are larger than the one-hit gap in the pilot; this small experiment does not establish a noise band or causation. The no-regression condition was not demonstrated, so the Rust prototype was removed. Artifact: `.artifacts/12h/grounding-actions-expanded.json`.

**Next hypothesis:** A coordinate click can produce the intended effect without providing evidence to the engine. [Proposed ADR](../adr/0036-vision-action-postconditions.md): verify a specific, trusted postcondition on the approved target. A click return, generic UI diff, or model verdict is not proof. No product behavior changed.

## Track 2 — Drawn-target repeatability

**Hypothesis and method:** The exact-name reflex cannot find the fixture's drawn targets in UIA. To check whether the previous five paired losses came from the fallback itself or ordinary live variability, ran eight interleaved rotations of only the two drawn targets, first with the same control executable in both arms and then with the prior reflex binary in the second arm. Each arm had a fresh fixture per trial.

**Verification and decision:** Control vs. control scored 14/16 vs. 16/16 exact activations, with 34 planner calls each and 4,011.2 vs. 4,353.7 ms median CLI wall. One control trial failed before a click and another activated twice. Control vs. prototype repeat scored 14/16 vs. 13/16, 35 vs. 32 calls, and 3,872.9 vs. 4,568.6 ms. No drawn-target run committed. The repeat gap is smaller than the observed A/A gap, but it does not explain the earlier 16/16 vs. 11/16 result, and one A/A run is not a reliable equivalence bound. The exact-name code does not modify construction of the planner request on a miss. No raw prompts or captures were recorded, so live snapshot/image equivalence was not measured. Keep the prototype out. Artifacts: `.artifacts/12h/grounding-actions-aa.json` and `.artifacts/12h/grounding-actions-drawn-repeat.json`.

**Next metric:** Duplicate activations also occur with identical control builds. In the expanded comparison, the same control flow was reachable after an already-successful coordinate click: the trace recorded no observed effect, and the planner could issue another coordinate click in the same batch or later steps. ADR 0036's task-specific evidence is a conservative candidate for preventing later unnecessary input without calling an unverified action successful. A one-action budget for an explicitly single-click task is a separate candidate; test both against delayed effects and actual misses before changing behavior.

## Chrome live test startup

**Hypothesis and decision:** The previous live-test launcher briefly reserved and released a port before launching Chrome, polled only TCP, then proceeded even after readiness timed out. Chromium's DevTools server can instead bind an ephemeral port atomically and publish it in the isolated profile's `DevToolsActivePort` file. The tests now wait for that file and a page WebSocket advertised by `/json/list`, fail at startup with diagnostics, and never retry the product connection.

**Verification:** Windows Chrome passed all four parallel live tests. Two Ubuntu 26.04 jobs with the readiness change diverged: job `154729840480` (image version `20261214.36.1`) passed all four; job `154729812515` (image version `20261129.15.1`) timed out without a usable port file or Chrome stderr (discovery was never attempted). That timeout is upstream of the product connection, not a race between discovery and connection. The original launcher could proceed without readiness, but the reason Chrome did not publish an endpoint on the failing runner is unresolved. The runner image difference is a lead, not a demonstrated cause.

## Track 2 — Replan after an unverified coordinate click

**Hypothesis and method:** [Source review and candidate designs](../research/unverified-coordinate-clicks.md). The Rust prototype ended the current batch after an unverified coordinate click, stopped recipe replay, and asked the planner to reassess using the new UIA snapshot and a fresh screenshot where available. Tests showed that it dropped queued actions, allowed a corrective click from a fresh plan, and kept a planner's `done` indeterminate without evidence.

Ran two eight-rotation interleaved comparisons, drawn targets only (16 trials per arm), with Ollama Qwen3-VL-4B-Instruct and a fresh fixture per trial. The A/A reference used the same existing debug CLI executable in both arms; A/B used matched release builds. Latency is comparable within each pair, not across the two build profiles.

| Run | More than one activation | Same target activated more than once | Exact activations | Planner calls | Median CLI wall |
| --- | ---: | ---: | ---: | ---: | ---: |
| A/A first control | 0/16 | 0/16 | 13/16 | 32 | 3,453.6 ms |
| A/A second control | 1/16 | 1/16 | 15/16 | 34 | 4,583.5 ms |
| A/B control | 1/16 | 0/16 | 14/16 | 34 | 3,944.1 ms |
| A/B prototype | 0/16 | 0/16 | 15/16 | 34 | 4,161.4 ms |

The A/B control's extra activation was Juniper then Quartz in one batch, not a same-target repeat. All arms had zero verified or false commits. Fireworks Qwen4-Max on the five-task Windows suite committed 5/5 cold and 5/5 warm on both builds (14/0 planner calls each). Mean engine wall was 2,844.7/703.7 ms control and 2,974.0/686.9 ms prototype. Reset the synthetic Notepad draft before each two-pass run; other app state was not fully reset.

**Decision:** Reverted the prototype and its tests. The one-trial decrease in multiple activations and one-trial increase in exact activations are within the observed A/A spreads. Same-target repeats tied and the prototype did not save calls. A targeted follow-up should test duplicate-prone tasks with delayed feedback and measure recovery after missed clicks. Artifacts: `.artifacts/12h/duplicate-{aa,ab,waa-control,waa-candidate}.json`.

## Qwen4-Max reply recovery and cold-suite latency

**Results and decisions:** [Research, method, and artifacts](../research/qwen4-reply-recovery-and-cold-latency.md). Recaptured all 37 misses from the 1,272-row benchmark because the original replies were not stored. On identical captured replies, the evaluator recovered three extra hits on the affected rows and improved the full Windows runs from 150/159 to 152/159 (seed 42) and 152/159 to 153/159 (seed 17). Kept the evaluator recovery only; Rust continues to reject malformed action plans.

The cold five-task control committed 5/5 at 2.60 calls/task and 2,706.0 ms mean wall, including 1,966.04 ms planning. A tighter snapshot cap lost two commits and took 3,251.4 ms; a six-action cap with batching guidance kept 5/5 but saved no calls and took 3,130.7 ms. Reverted both latency prototypes.

## Fireworks planning: cache routing and buffered streaming

[Research and safety decisions](../research/fireworks-planning-latency.md). Interleaved two two-pass runs per candidate with four controls, including the final identical-control reference. All arms used Fireworks Qwen4-Max and the same release CLI with the same loopback measurement path. Each run used a fresh recipe file and a reset synthetic Notepad draft; other app state was not fully reset.

| Run | Cold / warm commits | Cold calls/task | Cold plan ms/task | Cold wall ms/task | Provider TTFT ms/call | Cached tokens |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Control 1 | 5/5 / 5/5 | 2.80 | 3,384.2 | 4,111.9 | 824.8 | 0 |
| Cache 1 | 5/5 / 5/5 | 2.60 | 4,017.9 | 4,749.7 | 1,158.8 | 0 |
| Stream 1 | 5/5 / 5/5 | 2.60 | 2,001.2 | 2,732.0 | 448.9 | 0 |
| Control 2 | 5/5 / 5/5 | 2.80 | 2,755.7 | 3,506.1 | 687.6 | 0 |
| Stream 2 | 5/5 / 5/5 | 2.60 | 4,384.5 | 5,544.2 | 1,348.1 | 0 |
| Cache 2 | 5/5 / 5/5 | 2.60 | 3,093.2 | 3,934.6 | 783.5 | 0 |
| A/A control 1 | 5/5 / 5/5 | 2.80 | 2,427.6 | 3,202.4 | 511.7 | 0 |
| A/A control 2 | 5/5 / 5/5 | 2.60 | 2,657.7 | 3,364.1 | 723.0 | 0 |

Warm passes made zero planner calls. Plan is the sum of step plan durations, averaged over five tasks. Fireworks returned a cache count on all 107 cold requests but reported zero on every arm. With no tool catalog on this suite, the cache arm only differed in session affinity; a catalog reorder was not exercised. Stream 1 / Stream 2 mean client time to first content was 593.7 / 1,504.7 ms; mean time to last content was 758.2 / 1,671.6 ms. The first-to-last span is not an estimate of time saved by early action: it does not identify when the first action was valid. The stream was buffered through terminal status so Rust could still validate the full plan. The second stream run coincided with a local gate run and slower warm tasks; that may confound wall time but does not establish the reason for slower provider TTFT.

**Decision:** No product change retained. Neither measured variant repeated a wall or plan win, and the call-count difference also occurred between identical controls. Early execution and verify overlap were not measured; both would require a different boundary between untrusted predictions and authoritative state. Artifacts: `.artifacts/12h/planning-{1..8}-<arm>-{suite,trace}.json`; the local measurement probe is `.artifacts/12h/planning-probe.py`.

## T4 Qwen3-VL-4B: edge-gated zoom

[Research, screening, and full seeded comparisons](../research/local-qwen-zoom-latency.md). On the 159-row ScreenSpot-v2 Windows split, a 5% edge margin triggered stage 2 on 40/159 rows for each seed. Seeds 17 and 73 both matched full zoom at 140/159 versus 138/159 raw. Median latency was 1,686.8 and 1,716.3 ms (1.035× and 1.060× raw), compared with 3,170.0 and 3,113.0 ms for full zoom. Mean latency was 1.217× and 1.231× raw. The gate was selected on saved replies from the same split, so this is a repeatability result, not a holdout win.

**Decision:** Keep only the opt-in evaluator flag `--zoom-edge-margin` for `zoom_raw`. Leave the default unchanged. Stage-2 resize/crop and compact-prompt screening did not meet the targets. The next bottleneck is stage-1 image/prompt processing, not warm model load.

## T4 Qwen3-VL-4B: edge-gate holdout and visual token budget

[Holdout tables, token measurements, methods, and artifacts](../research/local-qwen-holdout.md). With the edge margin fixed at 0.05, raw/full zoom/edge-gated hit 130/125/131 of 147 on macOS and 126/128/127 of 150 on the seeded web/mobile sample. Edge gating took 1.409× and 1.317× raw median latency respectively, above the 1.2× target. Do not recommend it generally; keep raw as the default and the existing gate opt-in. No retuning.

Ollama's 1,024 visual-token floor explains why a client resize to 480 px barely changed prompt time. Median total prompt count was 1,111 at all four caps, although one larger input did use more tokens at the highest cap. Standalone llama-server's 1,024 ceiling kept 29/32 with only about 5% lower median request time; a 512 floor plus a 480 px client cap lowered median request time from 1,645.1 to 913.8 ms but dropped accuracy to 28/32. No token-budget change retained.
