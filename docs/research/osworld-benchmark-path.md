# The benchmark path: running compuse on OSWorld (and WindowsAgentArena)

Date: 2026-12-06.

## Question

ADR 0031 puts measurement first. How can compuse, an agent that works from the accessibility tree, be run on OSWorld-Verified so that its score is comparable with the leaderboard? It has to use the same tasks, the same VM, the same setup and the same evaluators, without rewriting OSWorld's Python evaluators.

## Sources (each opened)

- **[OSW-server]** xlang-ai/OSWorld, `desktop_env/server/main.py`, commit `98c0c7082d428ab7c713446b7e740b9c502374d9` (main, 2026-12-06), Apache-2.0 (LICENSE read). The Flask server that runs inside the VM:
  - `GET /accessibility` returns `{"AT": xml}`. On Linux the XML is built with pyatspi (`_create_atspi_node`), as follows.
    - The tag is the AT-SPI role name, with spaces turned into `-`.
    - `name` is a plain attribute.
    - States are `st:<state>="true"` (namespace `https://accessibility.ubuntu.example.org/ns/state`).
    - `cp:screencoord="(x, y)"` and `cp:size="(w, h)"` are set only when the node is visible and showing.
    - `val:value` holds the value interface.
    - Actions are `act:<name>_desc` and `act:<name>_kb`.
    - The node's text is the element text, with U+FFFC and U+FFFD removed.
    - Calc tables include only the cells that are showing. Depth is capped at 50.
  - On Windows the tree comes from pywinauto. The tags are *class names* (`node.class_name()`), with states in a Windows namespace.
  - `POST /execute` runs `{"command": [...], "shell": false}` with `subprocess.run`, with "no safety checks" (its own words). The reply is `status`, `output`, `error` and `returncode`.
- **[OSW-python]** Same commit, `desktop_env/controllers/python.py`.
  - The harness runs agent actions as `["python", "-c", PYAUTOGUI_PKGS_PREFIX + code]` through `/execute`.
  - The prefix sets `pyautogui.FAILSAFE = False` and overrides `pyautogui.isShiftCharacter`. On Linux the shifted-character set leaves out `<`.
- **[OSW-harness]** Same commit, `run.py`, `lib_run_single.py`, `desktop_env/desktop_env.py`.
  - Tasks are listed in `evaluation_examples/test_all.json` (domain → ids). Each task is stored at `evaluation_examples/examples/<domain>/<id>.json`.
  - `env.reset(task_config=example)` sets the task up. The harness then waits 60 s.
  - `env.evaluate()` runs the task's evaluator. For an *infeasible* task it returns 1 only if the last action in `env.action_history` is `"FAIL"`, so the driver must report a give-up through `env.step("FAIL")`.
  - `env.vm_ip` and `env.server_port` (default 5000) address the in-VM server.
- **[OSW-a11y-agent]** Same commit, `mm_agents/accessibility_tree_wrap/heuristic_retrieve.py`, `judge_node`. OSWorld's own accessibility-tree agent keeps nodes by role (items, buttons, text fields, `check-box`, `combo-box`, `entry`, `table-cell`…), visibility (`showing` and `visible` on Ubuntu) and interactivity (`enabled`, `editable`, `expandable`, `checkable`).
- **[PAG]** asweigart/pyautogui, commit `b4255d0be42c377154c7d92337d7f8515fc63234`, BSD-3-Clause.
  - Key names on X11 (`_pyautogui_x11.py`) include `esc`, `pageup`, `pagedown`, `backspace`, `delete`, `space` and `f1`–`f12`. Both `win` and `winleft` map to `Super_L`.
  - `typewrite` (alias `write`) presses one key per character. `\n` maps to Return.
- **[WAA]** microsoft/WindowsAgentArena README, commit `eb220c4dcf64babefc1bfc287edda91ab04132ed`, MIT.
  - A Windows VM benchmark, with UIA and win32 accessibility backends for its Navi agent.
  - We read the README only. Its server API was not read, so whether WAA serves `/accessibility` like OSWorld is **unverified**.

## Options

| Option | What it costs | Verdict |
|---|---|---|
| Conventional (ADR 0031's plan): a Linux AT-SPI backend in Rust (D-Bus), run inside the VM | A new native backend, plus installing compuse in the VM image | Deferred |
| Plug compuse in as an OSWorld `mm_agents` agent (predict → pyautogui strings) | Inverts our loop: OSWorld owns observe and act, so compuse's verify, memory and validation would have to be split across processes | Rejected |
| **Drive the in-VM server directly: `/accessibility` in, generated pyautogui through `/execute` out. OSWorld's harness does only reset and evaluate.** | One small crate with no native code. It sees the same tree OSWorld's accessibility-tree agents see. | **Adopted** |
| Rewrite OSWorld's evaluators in Rust | Months of work, and the scores stop being comparable | Rejected |

## What we adopt

- **`compuse-desktop-env`** maps the Ubuntu XML to `RawElement`.
  - Only visible and showing nodes are kept.
  - Pointer capabilities need bounds and the enabled state.
  - `password-text` is sealed: no name, no value, no `set_value`.
  - `set_value` on documents is limited to `document-text`. Select-all-and-type would wipe a spreadsheet, a presentation or a terminal.
  - Each handle encodes the element's bounds, because the act side is pointer-based.
- **Commands become pyautogui** (click at the centre; select-all, delete and `write` for `set_value`; `hotkey`; `scroll`/`hscroll`).
  - Typed text is embedded as a JSON string literal, which is also a valid Python literal. A test parses the generated code with Python's `ast` and checks that a hostile text yields only the expected calls.
  - Text outside printable ASCII is refused (`Unsupported`), because `pyautogui.write` cannot type it.
- **The driver, `scripts/osworld_run.py`.** For each task: reset, wait, run `compuse run --backend desktop-env --benchmark-vm`, report `FAIL` on give-up or `DONE` otherwise, and evaluate. Per task it records success, steps, planner calls, tokens, request bytes, time and dollars. The summary gives success rate, dollars and successes per dollar.
  - Dollars are computed only from prices the operator passes in. We never assume a price.
- **`--benchmark-vm`** approves confirmations automatically, and only with `--backend desktop-env`.
  - This is allowed because the VM is disposable and is reset before every task (ADR 0031: side effects only in a benchmark VM).
  - Password and card fields stay refused. Tasks that need the VM's sudo password will fail, and that cost is accepted.

## Open

- **No run against a real OSWorld VM yet.** That needs KVM or Docker with the OSWorld image, model spend, and the owner's approval.
- **The adapter has not seen real XML.** Running OSWorld's server code in this container was not permitted, so the parser is tested on a fixture written from the serializer source, not on captured output.
- **The shift-character override** is copied in idea from [OSW-python] (`<` is left out on Linux). The reason given for it is unverified.
- **WindowsAgentArena** has two possible paths: run `compuse` inside the Windows VM with the native UIA backend (ADR 0010), or parse the pywinauto XML, whose tags are class names (less semantic). Not built.
- **Non-ASCII typing**, for example through the clipboard. Not built.
