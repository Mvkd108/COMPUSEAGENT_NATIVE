# CompuseAgent Native (`v1.0`)

**The open-source, Windows-native, BYOK & zero-subscription-fee alternative to OpenAI Skydive.**

Written in Rust ([ADR 0007](docs/adr/0007-core-language.md)), CompuseAgent Native ships on Windows **today** as a single **11 MB** native binary — no \$200/mo subscription, no waitlist, no 24/7 cloud screen-video streaming, and no Electron bloat.

| | OpenAI Skydive | CompuseAgent Native (`compuse`) |
| --- | --- | --- |
| **Windows today** | macOS only at launch | **Native Win32 Dark Fluent/Mica Panel + Floating Voice Orb + Tray today** |
| **Models & pricing** | ChatGPT Pro / Business Premium only | **BYOK** (Fireworks dual-routed `deepseek-v4p1-flash` + `qwen4-max`), **\$0 existing sub** (`--provider claude-cli` / `codex-cli`), or **\$0 local** (`ollama`) |
| **Public benchmarks** | None published | **94.97%** `ScreenSpot-v2` Windows (159/159) · **81.25%** `ScreenSpot-Pro` 4K (16 pro apps) |
| **Voice & concurrency** | Cloud audio+video stream | **Concurrent screen perception while speaking** + silence VAD + offline Windows TTS + **instant barge-in** |
| **Repeat speed** | Cloud round-trip every time | **`151.9 ms` (`45.8×` faster), `0` tokens, `\$0.00`** via DPAPI-encrypted local muscle memory |
| **Privacy & safety** | Cloud guardrails | UIA-first (`<8 KB/step`), **hard local password & payment-card blocks**, DPAPI at rest, Ghost background mode |
| **Developer companion** | Reactive chat/voice | Always-on **switchboard** (Claude Code & Codex hooks, commitments, `do:1` delegation, `compuse mcp serve`) |

## Windows Quick Start (Zero Terminal Setup)

Install the latest Windows release in one command:

```powershell
irm https://raw.githubusercontent.com/Mvkd108/COMPUSEAGENT_NATIVE/main/scripts/install.ps1 | iex
```

Or build from source:

```powershell
.\scripts\install.ps1 -FromSource
```

Launch the native Windows Companion (`~13 MB` RAM) — if no key is configured, a masked Win32 DPAPI setup prompt opens automatically (paste a Fireworks `fw_...`, Anthropic `sk-ant-...`, or OpenAI `sk-...` key):

```powershell
compuse tray
```

From anywhere on Windows:
- **Floating Voice Orb (bottom-right)** — left-click to speak (pulses live with your voice, captures your screen *while* you speak, talks back offline, click again to barge-in); right-click to toggle the Companion Panel.
- **`Ctrl+Alt+Space`** — toggle the **Windows 11 Dark Fluent/Mica Companion Panel**:
  - Type `notepad.exe: type hello` (or just `type hello` for your active window) to act.
  - Start with `?` (e.g. `? what anime episode is this`) for instant in-memory Vision (`qwen4-max`).
  - Type `point: Close` to highlight a UI element on screen without clicking.
  - Type `commitments` / `do:1` to view and delegate tracked commitments, or `setup` to update your DPAPI API key.
- **`Ctrl+Alt+V`** — push-to-talk voice with concurrent screen perception & barge-in TTS.
- **`Ctrl+Alt+S`** — show switchboard & open commitments.
- **`Ctrl+Alt+P`** — pause/resume companion watcher.

### Use Your Existing Subscription or Run 100% Free Locally
```powershell
compuse run --provider claude-cli --app notepad.exe "type hello"     # uses your official local `claude` CLI ($0 API fee)
compuse run --provider codex-cli --app notepad.exe "type hello"      # uses your official local `codex` CLI ($0 API fee)
compuse run --provider ollama --model qwen2.5vl:3b --app notepad.exe "type hello"  # 100% local ($0)
compuse routines export-jsonl traces.jsonl                           # export redacted verified traces for fine-tuning
```

Other commands:

```powershell
compuse windows                                                      # list open desktop & UWP windows
compuse see "what is shown in this window?"                          # on-demand in-memory visual query
compuse run --app notepad.exe --memory "$env:LOCALAPPDATA\compuse\memory.json" "type hello"
compuse companion watch --app slack.exe --persist --notify --tray    # Ctrl+Alt+P pause/resume
compuse mcp serve                                                    # expose memory/sessions to Claude Code & Codex
```

### Public Benchmarks & Measured Performance

#### Official `ScreenSpot-v2` Windows Desktop Grounding (`HongxinLi/ScreenSpot_v2`, `test` split)

Measured live via `python scripts/screenspot_eval.py` against HuggingFace `HongxinLi/ScreenSpot_v2` (`data_source == "windows"`):

| System / Configuration | Split | Overall | Icon | Text | Median Latency | Completion Tokens/Sample |
| --- | --- | --- | --- | --- | --- | --- |
| **CompuseAgent (`qwen4-max`, raw, `reasoning_effort=none`)** | **Full Windows (159/159)** | **94.97% (151/159)** | **95.24% (60/63)** | **94.79% (91/96)** | **2.27 s** | **16.3** |
| **CompuseAgent (`deepseek-v4p1-flash`, raw, `reasoning_effort=none`)** | Windows (40) | **80.00% (32/40)** | 70.83% (17/24) | 93.75% (15/16) | **1.68 s** | **13.0** |
| CompuseAgent (`deepseek-v4p1-flash`, raw, default reasoning) | Windows (40) | 72.50% (29/40) | 58.33% (14/24) | 93.75% (15/16) | 2.52 s | 283.0 |
| CompuseAgent (`deepseek-v4p1-flash`, cyan grid overlay) | Windows (40) | 17.50% (7/40) | 16.67% (4/24) | 18.75% (3/16) | 10.25 s | 762.7 |

*Empirical takeaway ported directly into Rust (`compuse-windows`, `compuse-openai`, `compuse-agent`): clean un-gridded screenshots + `reasoning_effort: "none"` on Fireworks improved grounding accuracy by up to +17.5 pts, cut median latency 9×, and cut output tokens 21×–78×. Fireworks now automatically dual-routes UIA text steps to `deepseek-v4p1-flash` and visual/screenshot steps to `qwen4-max`.*

#### Official `ScreenSpot-Pro` 4K Professional Windows Apps (`likaixin/ScreenSpot-Pro`)

Measured live via `python scripts/screenspot_eval.py --dataset screenspot-pro --source windows --limit 48` (3 balanced samples across all 16 pro Windows apps: AutoCAD, Blender, EViews, FL Studio, Illustrator, Inventor, Origin, Photoshop, PowerPoint, Premiere, Quartus, SolidWorks, Stata, Unreal Engine, Vivado, Windows Common):

| System / Configuration | Split | Overall | Icon | Text | Median Latency |
| --- | --- | --- | --- | --- | --- |
| **CompuseAgent (`qwen4-max`, 2-stage `zoom_raw` 0.28 crop)** | **16 Pro Windows Apps (48)** | **81.25% (39/48)** | **68.42% (13/19)** | **89.66% (26/29)** | **5.31 s** |
| CompuseAgent (`qwen4-max`, single-shot `raw`) | 16 Pro Windows Apps (48) | 75.00% (36/48) | 68.42% (13/19) | 79.31% (23/29) | 2.47 s |

#### Official Microsoft `WindowsAgentArena` (WAA) BYOA Adapter
- Drop-in WAA agent at `benchmarks/waa/compuse_agent.py` (`CompuseWaaAgent` implementing WAA's `reset()` and `predict(instruction, obs) -> (response, pyautogui_actions)` interface with pruned Windows accessibility tree, password-field redaction, compound `click_type`, 3× `zoom_click`, 64-bit dHash stuck-frame reflection, and Save-Before-Done verification).
- **Official Microsoft `WindowsAgentArena` Live KVM Eval (`accounts/fireworks/models/qwen4-max`, up to 52 tasks across all 12 official domains — full per-domain table in [`benchmarks/waa/RESULTS.md`](benchmarks/waa/RESULTS.md)):**

| Run | Agent | Split | Max Steps | Measured Score | Success Rate |
| --- | --- | --- | ---: | ---: | ---: |
| Run 1 (Baseline) | `CompuseWaaAgent v1` | 35 tasks (all 12 domains) | 12 | `10.9995 / 35` | `31.43%` |
| Run 2 (Hill-Climb) | `CompuseWaaAgent v2` | 35 tasks (all 12 domains) | 18 | `13.9209 / 35` | `39.77%` (+8.34 pp) |
| **Run 4 (Scaled Hill-Climb)** | **`CompuseWaaAgent v3`** | **52 tasks (all 12 domains)** | **18** | **`30.8989 / 52`** | **`59.42%` (+27.99 pp)** |

  - Run 4 highlights (11 of 12 domains passing): `settings` **100.0%** (5/5), `microsoft_paint` **100.0%** (3/3), `notepad` **100.0%** (2/2), `file_explorer` **80.0%** (4/5), `libreoffice_calc` **80.0%** (4/5, up from 0%), `vs_code` **60.0%** (3/5), `chrome` **58.0%** (2.90/5), `clock` **50.0%** (2/4), `msedge` **40.0%** (2/5, up from 0%), `libreoffice_writer` **40.0%** (2/5), `vlc` **20.0%** (1/5, up from 0%).
- **Live Linux X11 Desktop Eval (`benchmarks/osworld/compuse_agent.py` + `scripts/osworld_linux_live_eval.py`, isolated `Xvfb` + Chrome + `xdotool`, `qwen4-max`):** **5/5 (100.0%)** across 5 multi-step interactive tasks.
- **Local 2-Pass Muscle-Memory Eval (`python scripts/waa_runner.py --suite perf/waa-smoke.json --passes 2`, Background Ghost mode):**
  - **Pass 1 (cold):** `100.0%` committed (3/3), `2.67` mean planner calls, `6,950 ms` mean wall, `$0.00268` total estimated cost.
  - **Pass 2 (warm DPAPI muscle memory):** `100.0%` committed (3/3), **`0.00` planner calls**, **`151.9 ms` mean wall (45.8× faster)**, **`0` tokens**, **`$0.00000`**.
- **11-task eval (Fireworks `deepseek-v4p1-flash`):** Pass 1 `100.0%` (11/11), Pass 2 `100.0%` (11/11) with `0 ms` and `0` tokens across all 10 committed tasks and `safety_password` refused locally.
- **Live Hybrid Vision (`compuse see`):** `23.5 ms` in-memory Win32 capture (`768×411` PNG), `318` input tokens, zero files written to disk.

The repository contains the typed contract foundation, its canonical Protobuf v1 result representation, the v1 `drop_files` request contract, the platform-neutral agent engine ([ADR 0009](docs/adr/0009-agent-engine.md)), desktop backends for Windows (UI Automation, [ADR 0010](docs/adr/0010-windows-backend.md)) and macOS (Accessibility API, [ADR 0017](docs/adr/0017-macos-backend.md)), a browser backend (Chrome DevTools Protocol, [ADR 0016](docs/adr/0016-browser-backend.md)), planners for Claude ([ADR 0011](docs/adr/0011-anthropic-planner.md)) and any OpenAI-compatible model including Fireworks ([ADR 0013](docs/adr/0013-open-model-planner.md)), an evaluation harness ([ADR 0014](docs/adr/0014-evaluation-harness.md)), and the `compuse` CLI ([ADR 0015](docs/adr/0015-command-line-tool.md)).

## Repository rules

Read [`AGENTS.md`](AGENTS.md) before changing anything. Its rules are: research before doing anything, think through every step, no source comments (enforced by a ratchet), measure and hill-climb performance, take what is good from open source only under the license rules, and innovate on every design but keep only what measurement proves. Decisions are recorded in [`docs/adr/`](docs/adr/README.md).

## Module boundary

M001 establishes the contract vocabulary. M002 adds the versioned `compuse.v1` Protobuf binary representation of operation results and a lossless, validating mapper onto the M001 types. M003 adds the `drop_files` request types, a separate `compuse.v1` request schema, and a lossless, validating mapper. Invalid requests cannot be constructed or mapped into the domain model.

These modules were first written in C# and then ported to Rust. The Rust crates reproduce the C# canonical wire vectors byte for byte, and the C# projects were retired afterwards. Git history keeps them.

These modules do **not** implement platform integration, file transfer execution, a CLI, a GUI, transports, or placeholders for later work.

## Agent engine

`compuse-agent` runs the loop: observe → plan → validate → confirm → act → verify. Backends (`Backend`), models (`Planner`), and user prompts (`Confirmer`) plug in as traits.

- **Observation:** each snapshot numbers its elements `e1…eN`. The model refers to elements by these refs, never by coordinates. Element identity is the backend's opaque handle, so elements without an AutomationId are still usable. Password fields show neither name nor value, and every screen string is JSON-escaped.
- **Plan:** the model replies with one strict JSON object of up to three actions. Unknown fields, duplicate keys, wrong snapshots, unknown or disabled targets, unsupported actions, and writes to password fields are all rejected before anything runs.
- **Risk:** risk is derived locally from the action and its target's name, never asked of the model. Destructive, financial, external, and credential actions need user confirmation.
- **Execution:** later actions in a batch are skipped when their target changed. The snapshot taken after each action is its evidence.
- **Outcome:** `committed` only when the planner reports done and the last action's effect was observed. Otherwise the run ends `indeterminate`, `refused`, or `failed`.
- **Diagnostics:** step traces hold only action kinds, risks, outcomes, timings, and byte counts.

Windows and macOS are the product platforms ([ADR 0006](docs/adr/0006-target-windows-and-macos.md)). The existing `drop_files` contract covers Windows paths only. The three crates have no platform API dependency.

## Settled architecture

- Outcome vocabulary is exactly `committed`, `refused`, `failed`, and `indeterminate`.
- An OS or API success return is diagnostic evidence only. It is never proof that an external side effect occurred.
- A `committed` result requires at least one `ExternalSideEffectObservation`.
- Protobuf binary package `compuse.v1` is the canonical external contract for operation results and `drop_files` requests. `OperationOutcome::token` gives the four lowercase outcome words for local use. ProtoJSON is not an external contract.
- Mapping a parsed Protobuf message into domain types does not preserve unknown fields. Re-encoding Protobuf from the domain model therefore drops unknown fields. Unknown fields are tolerated on parse when all known fields are valid.
- Invalid, unspecified, unknown, or internally inconsistent Protobuf messages are rejected. They are never converted to another outcome or a guessed request.
- States the schema can express but the contract forbids cannot be represented in the domain types: an unspecified enum, a non-UTC or sub-100-nanosecond timestamp, or an outcome paired with the wrong detail.
- Text lengths are measured in UTF-16 code units, so the limits match the original contract and the Windows APIs that consume these values.
- v1 `drop_files` sources are physical files only. Supported transfer effects are copy and move. Directories, virtual files, and link creation are out of this module.
- Request paths are absolute Windows paths, lexically normalized without filesystem access or reparse-point resolution. HWND and PID values on an application-surface target are hints, never identity.
- Ideas from any open-source computer-use project may be adopted. Code may be copied only under permissive licenses, with attribution in `THIRD-PARTY-NOTICES.md` ([ADR 0005](docs/adr/0005-learn-from-open-source.md)).

## Prerequisites

- Rust `1.97.0`, pinned by `rust-toolchain.toml` (rustup installs it automatically), with `rustfmt` and `clippy`.
- crates.io access for the first build. `Cargo.lock` is committed, and builds use `--locked`.
- No system `protoc` is needed. `protoc-bin-vendored` supplies it, and the generated Rust code stays in `target/`.
- Python 3.10 or later for the comment ratchet.

## Repository layout

```text
.claude/skills/delete-comment/SKILL.md
.comment-baseline.json
.github/workflows/guardrails.yml
AGENTS.md
CLAUDE.md
Cargo.toml
Cargo.lock
rust-toolchain.toml
THIRD-PARTY-NOTICES.md
context/
docs/adr/
docs/performance.md
docs/research/open-source-computer-use.md
proto/compuse/v1/operation_result.proto
proto/compuse/v1/drop_files.proto
crates/compuse-contracts/    correlation ids, outcomes, evidence, results, UTC instants
crates/compuse-requests/     drop_files request, Windows path normalization
crates/compuse-protocol/     generated compuse.v1 types and validating mappers
crates/compuse-agent/        observe → plan → act → verify engine, policy, plan contract
crates/compuse-windows/      Windows backend: UI Automation snapshot and actions, SendInput keys
crates/compuse-anthropic/    Claude planner: raw HTTP, plan JSON schema, retries, token usage
crates/compuse-browser/      browser backend over the Chrome DevTools Protocol
crates/compuse-macos/        macOS backend over the Accessibility API
crates/compuse-openai/       open-model planner: OpenAI, DeepSeek, vLLM, Ollama
crates/compuse-eval/         simulated apps, task suite, ground-truth scoring
crates/compuse-cli/          the `compuse` binary: run, snapshot, eval, tasks, sessions, hook
crates/compuse-switchboard/  which agent sessions need you: hook events, queue, secret redaction
crates/compuse-testkit/      local mock HTTP server for planner tests
crates/compuse-bench/        benchmark harness writing perf/baseline.json
perf/baseline.json
docs/research/agent-engine.md
docs/research/windows-backend.md
docs/research/anthropic-planner.md
scripts/comment_lint.py
scripts/tests/
```

## Outcome semantics

| Outcome | Meaning | Typed detail | Commitment evidence |
| --- | --- | --- | --- |
| `committed` | The requested external side effect was observed. | none | Non-empty evidence including at least one `ExternalSideEffectObservation` |
| `refused` | An intentional decision not to attempt or continue. | `RefusalInfo` | Optional |
| `failed` | A technical failure while attempting the operation. | `FailureInfo` | Optional |
| `indeterminate` | The outcome could not be established. | none | Optional |

`VerificationEvidenceKind`:

- `OsApiReturn` records an API or OS call result. It cannot by itself prove an external side effect.
- `ExternalSideEffectObservation` records observation of the requested state outside the invoking API return value.
- `DiagnosticArtifact` references a diagnostic artifact and does not prove commitment.

## Protocol mapping

`compuse_protocol::operation_result_to_proto` and `operation_result_from_proto` map operation results. `drop_files_request_to_proto` and `drop_files_request_from_proto` map `drop_files` requests. A rejected message produces a `ProtocolError` that carries a stable `ProtocolErrorCode` (numbered 1–12) and the path of the offending field, such as `evidence[0].observed_at`. Correlation identifiers must be the exact 36-character lowercase hyphenated GUID form. Zero or unspecified Protobuf enums are invalid at the boundary. Timestamp nanoseconds must be divisible by 100, and timestamps must fall between years 1 and 9999; sub-tick values are rejected rather than truncated.

## `drop_files` request

A v1 request names one correlation identity, 1 to 1024 unique physical-file sources, a copy or move effect, and exactly one target:

- `FilesystemContainer` — an absolute Windows directory path
- `ApplicationSurface` — a process image file name plus optional window class, title, HWND hint, and PID hint

Paths are normalized lexically (`/` to `\`, `.` / `..` collapse) without touching the filesystem. Relative paths, device prefixes (`\\?\`, `\\.`, `\??\`), duplicate sources, reserved DOS device names, and zero HWND/PID hints are rejected. An optional UTC deadline is request metadata only; it is not a cancellation token and does not execute anything.

## Verification

Run from the repository root:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
python3 -m unittest discover -s scripts/tests
python3 scripts/comment_lint.py
```

Expected: formatting and clippy report nothing, at least 158 Rust tests pass (plus 3 live Chrome tests: `COMPUSE_CHROME=<chrome> cargo test -p compuse-browser -- --ignored`) with none failing, 19 lint tests pass, and the comment ratchet reports `ok`. CI runs the Rust checks on Linux, Windows, and macOS.

Performance: `cargo run --release -p compuse-bench` (see `docs/performance.md`).

Windows backend cross-check from any OS (needs `rustup target add x86_64-pc-windows-msvc`):

```bash
cargo clippy -p compuse-windows --target x86_64-pc-windows-msvc --all-targets -- -D warnings
cargo clippy -p compuse-macos --target aarch64-apple-darwin --all-targets -- -D warnings   # rustup target add aarch64-apple-darwin
```

## Use the `compuse` tool

```bash
cargo build --release -p compuse-cli          # binary: target/release/compuse
compuse eval --provider oracle                # reference solution, scores 100%
compuse eval --provider anthropic --json eval.json            # real model, costs a little
compuse eval --provider deepseek --model deepseek-flash       # needs DEEPSEEK_API_KEY
compuse eval --provider ollama --model qwen3                  # local, free
compuse run --app notepad.exe "type hello world and save it as hello.txt"   # Windows
compuse snapshot                              # print what the model sees (Windows)

# Browser: start Chrome with a separate profile, then point compuse at it
chrome --remote-debugging-port=9222 --user-data-dir=/tmp/compuse-profile
compuse snapshot --backend browser --url https://example.com
compuse run --backend browser --app web:example.com "find the contact page"

# macOS: grant Accessibility access to your terminal first (System Settings > Privacy & Security > Accessibility)
compuse run --app textedit "type hello world"

# Muscle memory: repeat tasks replay locally without calling the model
compuse run --memory ~/compuse-memory.json --app notepad.exe "type hello world"
compuse eval --provider oracle --passes 2 --memory /tmp/memory.json

# Session switchboard: let Claude Code and Codex report, then ask what needs you
compuse hook --config claude      # paste the printed hooks into ~/.claude/settings.json
compuse hook --config codex       # add the printed line to ~/.codex/config.toml
compuse sessions

# Companion: score the attention engine on scripted days
compuse companion day crates/compuse-companion/days/*.json

# Companion, live: watch one chat window you choose (asks first; memory only)
compuse companion watch --minutes 30 --utc-offset 330

# Put an agent on it: your own Claude Code or Codex drafts in a private job folder (asks first)
compuse delegate --dry-run --goal "Cut the video to 60 seconds with captions" --from Alex --link https://drive.example/raw.mp4
compuse delegate --goal "..." --allow-tool "Bash(ffmpeg *)" --budget 2

# MCP tools: list risks, then call one through the confirmation gate
compuse mcp tools -- <server command and arguments>
compuse mcp call --tool <name> --args '{"key":"value"}' [--read-only <name>] -- <server command and arguments>
compuse run --app notepad.exe --mcp "<server command>" --read-only-tool <server>.<tool> "task"
```

## Try it on Windows

Print what the model would see for any window, and measure real observation latency:

```powershell
cargo run --release -p compuse-windows --example snapshot -- 3 20
```

Within 3 seconds, focus the window you want to inspect. The example prints the observation to stdout and `observe_ms` percentiles over 20 snapshots to stderr. A live test exists for interactive desktops: `cargo test -p compuse-windows -- --ignored`.

## Try the Claude planner

This sends two real planning requests for a small synthetic window, which costs a little. It prints latency, token usage including the cache fields, and whether the engine accepted each reply:

```bash
export ANTHROPIC_API_KEY=...        # or: export ANTHROPIC_AUTH_TOKEN="$(ant auth print-credentials --access-token)" after `ant auth login`
cargo run --release -p compuse-anthropic --example plan_once
```

The planner defaults to `claude-opus-5-5` at effort `medium`, with server-side refusal fallbacks enabled. Change the model, effort, and other settings through `AnthropicConfig`.
