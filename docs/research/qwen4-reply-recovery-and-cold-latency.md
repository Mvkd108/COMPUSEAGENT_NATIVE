# Qwen4-Max reply recovery and cold-suite latency

## Can format recovery improve grounding?

The published [full ScreenSpot-v2 run](../../benchmarks/screenspot-v2-all-qwen4-max-raw.json) records parsed predictions but not reply text. All 1,272 rows were scanned: six unparsed in total (three Windows, two Android, one shop), and 31 other misses. Of nine Windows misses, six were parsed. Original response text cannot be reconstructed.

Re-requested all 37 affected row IDs, with the same raw prompt, Qwen4-Max, temperature zero, and reasoning effort none. On the new responses, 34 parsed, six hit, and three were malformed as `{"x": 711, 278}` (row 11), `{"x": 912, 81}` (740), and `{"x": 578, 552}` (1236); all three would hit if the sole unlabeled second coordinate were read as y. The two full Windows reruns also produced `{"x": 661, y": 497}` and other instances of that missing opening quote. None of the remaining parsed misses in the targeted recapture were explained by these forms.

Score each captured reply with both parsers, without changing API requests. This isolates parser behavior from model variance and does not retroactively alter the published benchmark.

| Capture | Legacy parsed → candidate | Legacy hits → candidate |
| --- | ---: | ---: |
| Historical misses recapture (37) | 34 → 37 | 6 → 9 |
| Windows, requested seed 42 (159) | 157 → 159 | 150 → 152 |
| Windows, requested seed 17 (159) | 158 → 159 | 152 → 153 |

Only the standalone evaluator accepts these specific malformed point shapes, using whole-reply matches. It rejects duplicate coordinate keys, multiple points, extraneous object keys, and nonnumeric or out-of-range coordinates. The explicitly contracted parsers and original benchmark artifact are unchanged.

The live Rust path instead requests JSON object mode and validates a complete plan (snapshot ID, status, actions, exact fields, coordinate bounds, and locally enforced risk). Its existing strict JSON decoder rejects analogous malformed actions; neither these screenshot-only replies nor the cold traces establish that this is a product failure. Do not repair potentially actionable malformed output. Added tests that prove both malformed shapes are rejected when embedded in a Rust coordinate action.

Captures: `.artifacts/12h/qwen4-misses-recapture.json` and `.artifacts/12h/qwen4-windows-parser-{42,17}.json`. Windows capture command: `python scripts/screenspot_eval.py --source windows --limit 159 --mode raw --model accounts/fireworks/models/qwen4-max --workers 6 --seed SEED --dump-replies --out PATH`.

## Can the cold five-task suite halve wall time?

Used the existing Windows suite with Fireworks Qwen4-Max, one pass and a fresh recipe file per release build. Reset Notepad's synthetic draft before each run; other app state was not fully reset. Collected each CLI JSON report before the runner removed it. Timings are mean milliseconds per task, summed over reported steps. Planning measures the full provider call here, not first-token delivery. Wall time also includes work outside the four buckets.

| Variant | Commits | Calls/task | Observe | Plan | Act | Verify | Wall |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Control | 5/5 | 2.60 | 161.67 | 1,966.04 | 88.62 | 486.18 | 2,706.0 |
| Snapshot cap 80 → 24 | 3/5 | 3.20 | 149.06 | 2,632.75 | 54.39 | 371.61 | 3,251.4 |
| Batch max 3 → 6, prompt to group visible controls | 5/5 | 2.60 | 145.78 | 2,426.84 | 74.23 | 480.39 | 3,130.7 |

Planning was 73% of control wall time. A 24-element cap targeted a more than threefold reduction in the maximum number of rendered elements, but Explorer and Chrome were refused; the Chrome trace attached two screenshot requests after the stalled steps. The longer-batch candidate targeted fewer planning round trips without removing per-action checks. Calculator used one four-action batch but still took three calls; the whole suite also tied the control in calls. Neither candidate halved latency or improved it, and both were removed.

Artifacts: `.artifacts/12h/cold-profile-{control,cap,batch}.json` and `.artifacts/12h/cold-suite-{control,cap,batch}.json`.
