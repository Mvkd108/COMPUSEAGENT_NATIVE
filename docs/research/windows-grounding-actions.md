# Resettable Windows grounding actions

Can the Rust exact-name UIA reflex reduce planner calls without sacrificing independently verified task success on targets that require vision?

Microsoft's Windows Forms [.NET 9 Control.Click](https://learn.microsoft.com/en-us/dotnet/api/system.windows.forms.control.click?view=windowsdesktop-9.0) and [Control.MouseClick](https://learn.microsoft.com/en-us/dotnet/api/system.windows.forms.control.mouseclick?view=windowsdesktop-9.0) documentation distinguishes control activation from mouse input. The fixture uses a native button's Click event for discoverable targets and the form's MouseClick event plus bounds hit testing for drawn targets. In both cases, the fixture records the activated target and updates a visible status label. The oracle requires exactly one activation and the right target, independently of the engine's outcome.

The earlier locator fixture never performed an action. The alternatives for this experiment were a resettable fixture driven through the existing Rust planner and verifier, or a separate point-only planner and visual verifier. The first isolates the UIA change, estimates the effect on calls and latency, and does not introduce a new coordinate action or evidence rule. The second changes both grounding and completion semantics and was not run.

On a dedicated logged-in Windows desktop with Ollama and Qwen3-VL-4B-Instruct running, supply the ordinary CLI binary and the exact-name invoke prototype binary. The prototype uses the same planner and capture path on misses. Restart the form for each trial, rotate target positions, alternate control/candidate order, and use no recipe book. The runner checks that the two native names appear in the CLI snapshot and the two drawn names do not. Run without other interactive windows or user input: the existing fallback can move the mouse and send clicks.

To reproduce the candidate from the control, change only the exact-name invoke reply in `crates/compuse-agent/src/reflex.rs` to status `continue` and action key `do`. In `crates/compuse-agent/src/engine.rs`, record whether that reflex produced the plan, and after ordinary batch execution, trace recording and end handling, return committed only if that reflex ran and `run.last_effect_observed` is true. Keep the ordinary handling of planner and replay plans, and do not add evidence for coordinate clicks.

```powershell
python benchmarks/windows-grounding-actions.py --control .artifacts/12h/uia-binaries/control.exe --candidate .artifacts/12h/uia-binaries/candidate.exe --out .artifacts/12h/grounding-actions.json
```

| Target path | Version | Exact activations | Verified commits | Planner calls | Median CLI wall |
|---|---|---:|---:|---:|---:|
| UIA | Control | 3/4 | 0/4 | 7 | 4,329.0 ms |
| UIA | Prototype | 4/4 | 4/4 | 0 | 165.9 ms |
| Drawn | Control | 3/4 | 0/4 | 8 | 3,737.9 ms |
| Drawn | Prototype | 2/4 | 0/4 | 8 | 5,377.0 ms |

There were no false commits. The native path has a measured win on this fixture. The overall oracle hit count tied at 6/8, but the drawn targets did not preserve observed success and neither binary committed a drawn-target operation. Drawn targets did exercise the genuine visual path: successful trials contain `click_point` in the action trace. The Rust verifier does not return external-side-effect evidence for this coordinate command, even when the fixture independently records the intended activation. The prototype did not change that path, so the one-hit spread does not establish that it caused a fallback regression. No Rust change was retained: the independent oracle is benchmark-only, not product evidence, and this experiment did not qualify the combined path.

The expanded rerun used the same command with `--candidate .artifacts/12h/uia-binaries/exact-reflex.exe`, `--rotations 8`, and `--out .artifacts/12h/grounding-actions-expanded.json`. The [experiment log](../experiments/windows-12h-log.md#track-2--expanded-exact-name-uia-trial) records the result. Three candidate vision misses ended with a planner error before any activation; the other two recorded multiple activations. A control-vs-control repeat would quantify live planner noise; the expanded run compared builds, not repeated controls.
