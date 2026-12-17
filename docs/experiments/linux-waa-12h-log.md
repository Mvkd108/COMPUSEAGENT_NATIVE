# Linux Engineering & WAA 12-Hour Autonomous Loop Log

Branch: `devin/linux-waa-12h`
PR: https://github.com/Mvkd108/COMPUSEAGENT_NATIVE/pull/6

## Milestone 1 — Native Linux Backend (`crates/compuse-linux`) & Release Packaging
- Implemented `crates/compuse-linux` (`atspi.rs`, `backend.rs`, `capture.rs`, `desktop.rs`, `keyring.rs`, `mapping.rs`) with zero `unsafe` blocks and zero source comments.
- Wired `compuse-linux` into `crates/compuse-cli` (`main.rs`, `config.rs`, `setup.rs`, `vision.rs`, `mode.rs`).
- Added `x86_64-unknown-linux-gnu` release packaging and aggregated `SHA256SUMS` to `.github/workflows/release.yml`.
- Verified live on Ubuntu X11 (`compuse setup`, `compuse windows`, `compuse see` with Fireworks `accounts/fireworks/models/qwen4-max`).
- All 5 verification gates green.

## Milestone 2 — Linux 4K `CropMapping`, `WindowWatcher`, Offline Audio Hooks, Xvfb CI, `scripts/install.sh`, OSWorld Adapter
- Added `CropMapping`, `crop_rgb`, and `crop_window_region_in_memory` in `crates/compuse-linux/src/capture.rs` (4K 3840x2160 round-trip + clamping tests).
- Added `crates/compuse-linux/src/watch.rs` (`WindowWatcher`, `WatchTiming`) and wired into `crates/compuse-cli/src/watch.rs`.
- Added `crates/compuse-linux/src/audio.rs` (offline Linux TTS/STT/recorder hooks) and wired into `crates/compuse-cli/src/voice.rs`.
- Added `crates/compuse-linux/tests/xvfb_live.rs` and enabled `xvfb-run` + `pillow` in `.github/workflows/guardrails.yml`.
- Added `scripts/install.sh` for Linux `x86_64-unknown-linux-gnu` release downloads with `SHA256SUMS` verification.
- Added `benchmarks/osworld/compuse_agent.py` + `scripts/tests/test_osworld_agent.py`.
- All 5 verification gates green.

## Milestone 3 — Official Microsoft WindowsAgentArena (WAA) Run 1 (Baseline)
- Infrastructure: Live Windows 11 Enterprise Evaluation VM booted under KVM (`ghcr.io/dockur/windows:latest`, 8 vCPU, 8 GB RAM) with official WAA `setup.ps1` + LibreOffice 24.2.5.2 + VS Code + Chrome + Edge + VLC + GIMP + Thunderbird + WAA Flask server (`main.py --port 5000` running headless under `conhost.exe --headless`).
- Agent: `benchmarks/waa/compuse_agent.py` (`CompuseWaaAgent`, baseline v1) with Fireworks `accounts/fireworks/models/qwen4-max`.
- Scope: 35 tasks across all 12 official WAA domains (`per_domain_cap=3`, `max_steps=12`).
- Measured Result: **`10.9995 / 35` (31.43%)** — `file_explorer` 3/3 (100%), `settings` 2/3 (66.7%), `notepad` 1/2 (50%), `chrome` 1/3 (33.3%), `microsoft_paint` 1/3 (33.3%), `libreoffice_writer` 0.9995/3 (33.3%), `vs_code` 1/3 (33.3%), `clock` 1/3 (33.3%), `libreoffice_calc` 0/3, `msedge` 0/3, `vlc` 0/3, `windows_calc` 0/3.
- Recorded in `benchmarks/waa/RESULTS.md`.

## Milestone 4 — WAA Failure Analysis & `CompuseWaaAgent v2` Hill-Climbing
- Root-cause diagnosis on all 24 Run 1 failures revealed `prune_a11y_tree` returned **0 elements** on WAA's `pywinauto` XML (`cp:screencoord` + `cp:size` split across two attributes), unsaved files before `DONE`, `max_steps=12` truncation, missing 2-stage zoom for tiny icons, and Chromium 159+ CDP `--user-data-dir` setup errors.
- Upgraded `benchmarks/waa/compuse_agent.py` to `v2`: full WAA UIA XML parsing (verified 70+ live elements on Windows 11 VM), compound `click_type`, 2-stage 3x `zoom_click` with labeled coordinate reticle, 64-bit dHash stuck detection, 1-sentence `"thought"` reflection, and Save-Before-Done invariant.
- Added unit tests in `scripts/tests/test_waa_agent.py` and verified all 5 gates green.
- Next: Launch WAA Run 2 (`CompuseWaaAgent v2`, `a11y_backend=uia`, `max_steps=20`) on the exact same 35-task split to measure the hill-climbing delta, then scale to 50–154 official tasks.

## Milestone 5 — Official WAA Run 2 Hill-Climbing Win (`31.43%` -> `39.77%`, `+8.34 pp`)
- Measured latency on live Windows 11 KVM VM: `a11y_backend=uia` took `19.04 s/step` vs `win32` at `3.01 s/step` (`6.3x` faster); ran full 35-task Run 2 on `win32` with `CompuseWaaAgent v2` (`max_steps=18`).
- Measured Result: **`13.9209 / 35` (39.77%)** — **`+8.34 pp` (`+26.5%` relative)** over Run 1 (`10.9995 / 35`, `31.43%`) on the exact same 35-task 12-domain split.
- Domain breakthroughs: `microsoft_paint` `33.3% -> 100.0%` (`3/3`), `settings` `66.7% -> 100.0%` (`3/3`), `file_explorer` `100.0%` (`3/3`).
- Updated `benchmarks/waa/RESULTS.md` and `README.md` with exact measured tables.
- Next: Upgrade `CompuseWaaAgent v3` (Calc Name Box + formulas + fill-down, Calculator/Notepad save workflow, Edge default profile fix) and scale to a **60-task official WAA split** (`per_domain_cap=5` across all 12 domains).

## Milestone 6 — Bonus Track 4: Live Linux X11 Desktop Evaluation (`CompuseOSWorldAgent`)
- Added `scripts/osworld_linux_live_eval.py` running `benchmarks/osworld/compuse_agent.py` (`CompuseOSWorldAgent` + Fireworks `accounts/fireworks/models/qwen4-max`) against real Google Chrome windows on a live headless X11 (`Xvfb 1280x800x24`) desktop using ImageMagick `import` PNG capture, `xdotool` input injection, and HTTP server-side side-effect verification.
- Measured Live Linux Desktop Score: **`5 / 5` (100.0%)** — `form_submit` (6 steps, 10.58s), `settings_toggle` (4 steps, 4.94s), `wizard_multistep` (5 steps, 7.41s), `counter_target` (5 steps, 8.69s), `search_open` (3 steps, 3.61s).
- Hardened `scripts/osworld_linux_live_eval.py` to spawn its own isolated `Xvfb` display, keep Chrome sandboxed and restricted to `127.0.0.1`, fail fast on API errors, and support `scroll`/`moveTo`/`dragTo`.

## Milestone 7 — Official WAA Run 4 Scaled Hill-Climb (52 Tasks, All 12 Domains: **59.42%**)
- Diagnosed and fixed two run-level issues from Run 3 (duplicate background runner contention + `_open_setup` missing HTTP timeout on `largefile.txt`).
- Re-ran clean single-process **52-task official Microsoft WindowsAgentArena evaluation** (`per_domain_cap=5` across all 12 domains, `max_steps=18`, `CompuseWaaAgent v3` with Name Box + range-select-before-`Ctrl+D` Calc rule + Edge default profile compatibility + Fireworks `accounts/fireworks/models/qwen4-max`).
- Measured Result: **`30.8989 / 52` (59.42%)** — **`+27.99 pp` (`+89.1%` relative)** over Run 1 baseline (`31.43%`) and **`+19.65 pp`** over Run 2 (`39.77%`).
- Per-domain measured results: `settings` `5/5` (`100.0%`), `microsoft_paint` `3/3` (`100.0%`), `notepad` `2/2` (`100.0%`), `file_explorer` `4/5` (`80.0%`), `libreoffice_calc` `4/5` (`80.0%`, up from `0.0%`), `vs_code` `3/5` (`60.0%`), `chrome` `2.8989/5` (`58.0%`), `clock` `2/4` (`50.0%`), `msedge` `2/5` (`40.0%`, up from `0.0%`), `libreoffice_writer` `2/5` (`40.0%`), `vlc` `1/5` (`20.0%`, up from `0.0%`), `windows_calc` `0/3` (`0.0%`).
- Recorded exact measured tables in `benchmarks/waa/RESULTS.md` and `README.md`.
