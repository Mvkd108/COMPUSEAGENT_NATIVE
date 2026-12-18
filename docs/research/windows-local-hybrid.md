# Live Windows UIA-first grounding on a local VLM

Can an exact live accessibility match avoid local Qwen inference without losing grounding accuracy?

ScreenSpot-v2's Windows rows contain an image, target box, instruction, file name, type and source. The cached dataset schema and `fetch_hf_rows` expose no accessibility tree, HWND, or reproducible live app state. There is no way to query original state through UIA; using target labels or boxes to construct an artificial tree would leak the answer.

Microsoft's [AutomationElement.Current API](https://learn.microsoft.com/en-us/dotnet/api/system.windows.automation.automationelement.current) documents the live properties used by the fixture. Those properties expose names and screen-space bounds for native controls. The [Qwen coordinate research](local-vlm-coordinate-formats.md) records the prompt and scale for visual fallback.

Compare three routes on the same live WinForms fixture: vision on every target, exact UIA lookup only, and exact UIA lookup with vision fallback. Only an unambiguous, in-bounds UIA match skips vision. Drawing the other six labels directly onto the form makes them visibly present but absent from its accessibility tree. In contrast, feeding the complete tree and screenshot to the model would still require a call on every target; fuzzy UIA-only matching would need a separate test for near-duplicate names and ambiguous matches.

```text
python benchmarks/windows-local-hybrid.py --out .artifacts/12h/windows-local-hybrid-final.json
```

Run in an interactive Windows desktop with Pillow 13.0.0 and the same local Ollama Qwen3-VL-4B checkpoint. The fixture captures its own pixels and bounds once; it never clicks, invokes an app command, or saves a screenshot. The labels and expected rectangles are fixture-defined; the UIA matches come from a separate live query. Each of 12 targets was tested with requested seeds 42, 17 and 73. Repetition means 36 queries, not 36 distinct UI elements.

| Route | Hits | Model calls | Median selection excluding observation |
|---|---:|---:|---:|
| UIA only | 18/36 | 0 | Not measured separately |
| Vision only | 36/36 | 36 | 1,981.7 ms |
| Exact UIA + vision fallback | 36/36 | 18 | 960.9 ms |

One-time UIA observation took 168.2 ms and capture took 4.7 ms. The timing excludes those one-time costs and is not a full task latency. An earlier harness attempt found no controls because a control-type filter did not match this provider; the final run verifies all six expected accessibility matches before making a model request. The first timing probe reused the vision-only outputs for fallback; the table uses independently executed model calls for both routes.

This is a positive result on a controlled live grounding fixture, not a ScreenSpot score or a qualification of acting on a model-produced coordinate. The production engine already attaches a screenshot for sparse UIA snapshots or after two no-effect steps, but its Ollama planner must emit a validated snapshot/action envelope. Standalone Qwen `point_2d` is not such an envelope. The fixture does not show that adding this format to the existing planner improves task completion or that a geometric point can safely identify the action and the target's sensitivity. Validate those in a product-path prototype before porting or changing defaults.
