# Research: Hybrid Visual Grounding & Multi-App Switching

## Question

How should `compuse` combine structured accessibility trees (Windows UIA, macOS AX, browser CDP) with pixel-level visual grounding and cross-app switching so canvas/video/custom apps work without sacrificing our `<8 KB/step` latency, privacy, or `0 ms` muscle memory?

## Sources

1. **UFO2: The Desktop AgentOS** — Microsoft Research (2025, TMLR / arXiv, `microsoft/UFO`). Demonstrates hybrid control detection fusing Windows UIA with visual grounding (OmniParser-v2), unified GUI–API actions, and non-disruptive background execution.
2. **OmniParser / Set-of-Mark (SoM)** — Microsoft Research (2024–2025). Shows that structured element IDs outperform raw pixel prompting on standard widgets, while visual grounding is essential for unlabelled icons and canvases.
3. **UGround: Navigating the Digital World as Humans Do** — OSU NLP (ICLR 2025). Demonstrates resolution-independent normalized coordinate spaces (`0..1000`) for reliable visual grounding across heterogeneous DPIs and window sizes.
4. **UI-TARS-1.5** — ByteDance (2025). End-to-end vision-language GUI grounding model using normalized coordinates for click and drag actions.
5. **Muesli Windows (`Win32Desktop.cs`)** — `Muesli-HQ/muesli-windows` (Apache-2.0, commit `295f089c`). Proves `PrintWindow(PW_RENDERFULLCONTENT)` with blank-frame detection and `BitBlt` fallback on Windows.

## What We Adopt vs. Reject

Li et al., [ScreenSpot-Pro: GUI Grounding for Professional High-Resolution Computer Use](https://arxiv.org/abs/2504.07981) (2025), identifies small controls in dense professional interfaces as a distinguishing challenge. Can a single-call prompt help the model land inside the actual control rather than at the center of its container? Compare the unchanged normalized-point response to a prompt that asks the model to estimate the control's edges and use local layout to disambiguate repeats. This avoids drawing over small controls or adding a second model call. See the [macOS experiment log](../experiments/macos-12h-log.md) for the paired results.

- **Adopt — Sparse-UIA Auto-Vision Trigger:** Keep 95% of steps UIA-only (`0` pixels sent, `<8 KB/step`). Automatically capture and attach an in-memory downscaled PNG (`capture_png_data_url`) only when `snapshot.interactive_count() < 5` (canvas, video player, game, unlabelled custom UI) or when vision is explicitly requested.
- **Adopt — Normalized `0..=1000` Visual Coordinates (`click_point`, `drag`):** Following UGround and UI-TARS, coordinates are normalized `0..=1000` relative to the target window frame, eliminating Windows DPI-scaling bugs.
- **Adopt — Allowlist-Gated `switch_app` Inside the Single Engine Loop:** Instead of UFO2's two-tier HostAgent/AppAgent LLM hierarchy (which adds extra model calls per switch), expose `switch_app` as a validated `Command` checked strictly against `Policy::allowlist`. An untrusted model can only switch between applications the user explicitly approved.
- **Reject — Continuous Video Streaming or Always-On Screenshots:** Rejected for privacy (no continuous pixel upload) and cost/latency (`<8 KB` UIA + `0 ms` muscle memory remains the primary path).
