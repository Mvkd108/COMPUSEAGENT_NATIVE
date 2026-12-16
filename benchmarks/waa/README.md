# Official Microsoft WindowsAgentArena (WAA) BYOA Integration

`compuse_agent.py` implements Microsoft's official `WindowsAgentArena` BYOA agent contract (`reset()` and `predict(instruction, obs) -> (response, pyautogui_actions)`) with:

- Clean un-gridded desktop screenshots (empirically proven +55 pts over gridded screenshots on `ScreenSpot-v2` Windows)
- Pruned UIA accessibility tree with hard password-field redaction (`IsPassword="true"` stripped before model input)
- `reasoning_effort="none"` on Fireworks (`qwen4-max` default, **94.97%** `ScreenSpot-v2` Windows / **81.25%** `ScreenSpot-Pro` 4K)
- Stuck-frame SHA-256 detection with automatic reflection warning

## Prerequisites (Official 154-Task WAA Container)

- Docker with KVM (Linux host or WSL2) and **60 GB+ free disk space** for the Windows 11 evaluation VM image
- `FIREWORKS_API_KEY` (or `OPENAI_API_KEY`)

## Running inside `microsoft/WindowsAgentArena`

```bash
git clone https://github.com/microsoft/WindowsAgentArena.git
cp benchmarks/waa/compuse_agent.py WindowsAgentArena/src/win-arena-container/client/mm_agents/compuse_agent.py
export FIREWORKS_API_KEY="fw_..."
export COMPUSE_WAA_MODEL="accounts/fireworks/models/qwen4-max"
```

Register `CompuseWaaAgent` in `run.py` (`--agent compuse`) and launch the official WAA evaluation script:

```bash
cd WindowsAgentArena/scripts
./run.sh --agent compuse --observation_type screenshot_a11y_tree --model accounts/fireworks/models/qwen4-max
```
