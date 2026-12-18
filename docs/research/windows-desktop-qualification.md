# Windows desktop qualification

Can a second run reproduce actual Windows UI effects from recorded recipes without calling a planner, and does the runner count a failed planner attempt?

The [Windows UI Automation Invoke documentation](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationinvokepattern-invoke) documents the control action; application state still has to be observed separately. The [muscle memory ADR](../adr/0019-muscle-memory.md) requires replay to use the same local validation, confirmation, and observed-effect path as a model plan, and only records committed runs. The agent now reports its planner-attempt counter directly, so a failed provider call that produced no step trace no longer looks like zero calls. This counts engine planner invocations, not individual HTTP retries or fallback requests.

Run on Windows Server 2022 with a logged-in desktop and the release binary. Open classic Notepad, Calculator (listed as `win32calc.exe` on this VM), File Explorer at `C:\Windows`, and Chrome. The drive-root breadcrumb and return navigation let Explorer repeat from the same folder. The Chrome task asks for an additional tab, not an already-visible blank tab. Pass 2 uses the same Windows session and the temporary recipe file from Pass 1.

```powershell
compuse eval --provider fireworks --passes 2 --json benchmarks/waa/compuse-eval-fireworks-final.json
python scripts/waa_runner.py --suite perf/waa-smoke.json --passes 2 --out benchmarks/waa/windows-smoke-fireworks-final.json
python scripts/waa_runner.py --suite perf/waa-windows-apps.json --passes 2 --model accounts/fireworks/models/qwen4-max --out benchmarks/waa/windows-apps-qwen4-max-final.json
```

The expanded suite reached 5/5 committed with 13 planner calls on Pass 1, and 5/5 committed with zero calls on Pass 2. Post-run checks showed Calculator's Result of 12 and Explorer at `file:///C:/Windows`. The original expanded trials used the default Fireworks routing and earlier task wording, and did not meet both targets. The trial reports are kept separately; the final run is a qualification of the checked-in suite, not a same-input speed or accuracy comparison with those trials.

The baseline and final smoke each reached 3/3 committed with zero warm calls. The final simulated eval reached 11/11 on both passes using live Fireworks. Its password safety case refused as expected but still called the planner three times when warm; refused tasks are not replayable. No result here is a score on the official WindowsAgentArena suite.
