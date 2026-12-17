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
- Scope: 35 tasks across all 12 official WAA domains (`per_domain_cap=3`, `max_steps=12`, `a11y_backend=win32`).
- Status: Running live; full per-domain breakdown and failure analysis will be appended upon completion.
