# 0035. Benchmark OSWorld by driving the VM's desktop server

- Status: Accepted
- Date: 2026-12-06
- Governs:
  - the `compuse-desktop-env` crate (`parse_tree`, `bounds_of`, `pyautogui_code`, `PYAUTOGUI_PREFIX`, `DesktopEnvBackend`, `APPLICATION`);
  - `compuse run --backend desktop-env --server URL --benchmark-vm`;
  - `scripts/osworld_run.py`.
- Implements step 1 of ADR 0031 for OSWorld. Replaces that ADR's "Linux AT-SPI backend".

Research: `docs/research/osworld-benchmark-path.md`.

## Decision

compuse runs each OSWorld task itself, against the VM's own server:
- it observes through `GET /accessibility` (the AT-SPI XML that OSWorld's own accessibility-tree agents read);
- it acts through `POST /execute` with generated pyautogui code.

OSWorld's harness only resets the VM, records `DONE` or `FAIL`, and runs the task's evaluator. So the score comes from the same tasks, VM image and evaluators as the leaderboard.

Rules:
- Typed text is embedded as a JSON string literal, so the model can't inject Python. Text outside printable ASCII is refused.
- `set_value` on documents is allowed only for `document-text`. Select-all-and-type is never used on spreadsheets, presentations or terminals.
- Password fields stay sealed.
- `--benchmark-vm` auto-approves confirmations, and only with this backend. Its use is recorded in stderr.
- Dollars come only from prices passed to the driver.

## Alternatives considered (§8)

| Option | Expected effect | Why not now |
|---|---|---|
| Native AT-SPI backend over D-Bus, inside the VM | Same observation. Lower latency (no HTTP, no XML). | Much more code, plus a custom VM image. Revisit if `observe_ms` dominates. |
| compuse as an OSWorld `mm_agents` agent | Same score | Splits the engine's observe, act and verify loop across processes |
| Rust evaluators | None | It loses comparability |
| Screenshots for the leaderboard's vision setting | Comparable with the leaders' modality | Against ADR 0031's thesis. Hybrid observation is candidate 4. |

## Measurements

- No live OSWorld number exists yet. A run needs a VM host and model spend, and is the owner's call.
- Verified here:
  - the fixture tree parses;
  - generated code parses as Python;
  - a hostile string yields only `click`, `hotkey`, `press`, `sleep` and `write` calls;
  - the engine completes a task against a fake VM server through this backend (`tests/server.rs`), with one `/execute` call per action.
