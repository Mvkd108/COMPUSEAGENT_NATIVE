# Official Microsoft WindowsAgentArena (WAA) Measured Results

All numbers below are **real measured scores** from executing `benchmarks/waa/compuse_agent.py` against the official `microsoft/WindowsAgentArena` evaluators on a live Windows 11 Enterprise Evaluation VM under KVM (`8 vCPU`, `8 GB RAM`, `1280x800` display) using Fireworks `accounts/fireworks/models/qwen4-max`.

## Summary Across Hill-Climbing Runs

| Run | Agent Version | Model | Split | Max Steps | Score | Success Rate |
| --- | --- | --- | --- | ---: | ---: | ---: |
| Run 1 (Baseline) | `CompuseWaaAgent v1` | `accounts/fireworks/models/qwen4-max` | 35 tasks (all 12 domains, cap 3/domain) | 12 | `10.9995 / 35` | **31.43%** |

## Run 1 Per-Domain Breakdown (Baseline v1 — 35 Tasks, All 12 Domains)

| Domain | Tasks | Measured Score | Success Rate |
| --- | ---: | ---: | ---: |
| `file_explorer` | 3 | `3.0000 / 3` | **100.0%** |
| `settings` | 3 | `2.0000 / 3` | **66.7%** |
| `notepad` | 2 | `1.0000 / 2` | **50.0%** |
| `chrome` | 3 | `1.0000 / 3` | **33.3%** |
| `microsoft_paint` | 3 | `1.0000 / 3` | **33.3%** |
| `libreoffice_writer` | 3 | `0.9995 / 3` | **33.3%** |
| `vs_code` | 3 | `1.0000 / 3` | **33.3%** |
| `clock` | 3 | `1.0000 / 3` | **33.3%** |
| `libreoffice_calc` | 3 | `0.0000 / 3` | **0.0%** |
| `msedge` | 3 | `0.0000 / 3` | **0.0%** |
| `vlc` | 3 | `0.0000 / 3` | **0.0%** |
| `windows_calc` | 3 | `0.0000 / 3` | **0.0%** |
| **Total** | **35** | **`10.9995 / 35`** | **31.43%** |

## Run 1 Failure Analysis & Hill-Climbing Changes for Run 2 (`CompuseWaaAgent v2`)

1. **Zero UIA elements parsed in v1**: WAA's `pywinauto` accessibility XML emits `cp:screencoord="(x, y)"` and `cp:size="(w, h)"` as two separate attributes. `CompuseWaaAgent v1` expected a single 4-tuple attribute and dropped 100% of UIA elements (operating pixel-only). Fixed in `v2` (`_extract_rect` + `a11y_backend="uia"` -> 70+ live visible Windows UIA controls with exact `0..1000` centers).
2. **Unsaved documents before `DONE`**: Several Writer/Calc/Paint tasks completed the visual edit and called `DONE` without pressing `Ctrl+S` (for example `libreoffice_writer/0e763496` set the font to Times New Roman in 3 steps then exited without saving). Added explicit Save-Before-Done verification rules in `WAA_SYSTEM_PROMPT`.
3. **Step budget and compound actions**: Multi-step tasks (`settings` Night light schedule, `windows_calc` Date Calculation + saving `numdays.txt`) exhausted `max_steps=12`. Added compound `click_type` (click + optional clear + type + optional Enter in 1 step) and raised `max_steps` to `20`.
4. **Tiny toolbar icons**: Added 2-stage `zoom_click` (3x crop with global `0..1000` coordinate reticle overlay) for small Paint, LibreOffice, and Clock controls.
5. **Stuck-frame detection**: Replaced SHA-256-only check with perceptual 64-bit dHash (Hamming distance `<= 1`) so blinking carets and clocks do not hide stuck states.
6. **Chrome/Edge CDP setup on Chromium 159+**: Modern Chrome/Edge require `--user-data-dir` for `--remote-debugging-port=1337`; two Chrome tasks failed during WAA setup with `ECONNRESET` before step 1.
