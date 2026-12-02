# Open-source computer use: what to take

Researched 2026-12-02 through web search, plus a direct reading of `Muesli-HQ/muesli-windows` at its default branch. Licenses and capability claims marked as *reported* come from secondary sources. Read the LICENSE file at the exact commit before copying any code (`docs/adr/0005-learn-from-open-source.md`).

## Projects

| Project | What it is | Language | Platforms | License | Take |
| --- | --- | --- | --- | --- | --- |
| Vercel Labs `agent-desktop` | A CLI and C library that agents call. It reads apps through the accessibility tree and has no model inside. | Rust (per README development section) | macOS 13+, Windows 10 1809+, Linux (README) | Apache-2.0 (LICENSE read 2026-12-02) | Snapshot-and-ref model. Skeleton snapshots that read three levels deep. A tool that is not itself an agent. A C library surface. |
| `lahfir/agent-desktop` | Rust accessibility-tree CLI with `@e1`-style deterministic element refs | Rust | macOS (+) | verify | Ref format and snapshot envelope |
| Terminator (`mediar-ai`) | Playwright-style SDK and MCP server for desktop apps | Rust | Windows first, macOS experimental (reported) | verify | Selector language over roles and names; MCP surface |
| Cua / Cua Driver (`trycua/cua`) | Background computer use that acts on native apps without taking the cursor or focus. Also has Lume VMs and Cua Bench. | mixed | macOS, Windows, Linux (pre-release) | MIT (reported) | Background input without stealing focus; a benchmark harness |
| Microsoft UFO² / UFO³ | A Windows "AgentOS": a HostAgent with per-app AppAgents, hybrid GUI and API actions, UI Automation fused with vision, and agent work in a separate desktop session | Python | Windows; UFO³ orchestrates multiple devices | verify | Direct commands first with GUI fallback. UI Automation plus vision detection, reported to recover more than 25% of failed interactions. Per-app knowledge. Running in a separate desktop so the user is not interrupted. |
| Agent S3 (`simular-ai`) | Research agent; 72.6% on OSWorld, above the reported human baseline | Python | cross-platform | verify | Best-of-N runs with a judge, for hard tasks; a generalist planner with grounding specialists |
| browser-use | Browser agent that can attach to the system Chrome, where the user is already logged in | Python | any | verify | A dedicated agent browser profile that the user signs into once, plus an indexed list of DOM elements |
| UI-TARS-desktop (ByteDance) | Vision-driven desktop agent app | TypeScript | Windows, macOS | Apache-2.0 app code (reported); the model is separate | A vision-only fallback for apps that draw their own interface |
| OmniParser (Microsoft) | Screenshot → list of interactive elements | Python | any | CC-BY-4.0 (reported, from one aggregator); check the model weights separately | Vision grounding where the accessibility tree is empty |
| `AntonKhakhalin/open-computer-use`, `munim-computer-use` | Local MCP servers, accessibility first | Swift + Go; varied | macOS, Windows, Linux | verify | Background input, a visible agent pointer, the user's signed-in Chrome |
| Muesli Windows (ours) | Planner that proposes one action per observation, executed through UI Automation | C# | Windows | MIT | Safety model (see below) |

## Muesli Windows: keep and fix

Keep:

- Model output is hostile data: a strict JSON schema, one action per plan, and local validation of every action.
- Re-observe before every action. If the fingerprint changed, stop.
- An application allowlist, with window identity bound to the window handle, process ID, and process start time.
- Risk-tiered confirmation, a ban on password fields, and redacted traces.
- Semantic actions through UI Automation patterns rather than coordinate clicks.

Fix. These gaps are why it cannot "go deeper":

1. **The planner is blind.** It sends only automation IDs, control types, and bounds: no names, labels, or values. Fix: send role, name, and state, with secret masking.
2. **Elements without an automation ID, or with a duplicate one, are dropped.** Chromium, Electron, and many older Win32 apps lose most of their controls this way. Fix: assign stable refs from tree position plus role and name, as agent-desktop does.
3. **Only five action kinds.** Fix: add scroll, key chords, expand/collapse, toggle, select, drag, and a confirmed coordinate fallback grounded by vision.
4. **No memory between steps.** Fix: send the action history and a running task summary with each step.
5. **One window, five actions by default, and OpenAI only.** Fix: multiple windows and applications, budgets set per task, and pluggable providers, local models included.
6. **Only reachable from inside the Muesli voice mode.** Fix: ship as a CLI, an MCP server, and a library.

## The "deep" task: finding a movie scene in a signed-in streaming service

The demo described: the user is watching a "top 5 edits" video, and the agent finds the source movie on a streaming service the user is already signed into, then plays the exact scene.

Capabilities this requires:

1. **Read the current page:** title, description, comments, and captions of the edit video, to identify the movie and the scene. Muesli forbids page text today, so it cannot do this step.
2. **Search the web** to resolve the movie, and to learn which services carry it in the user's region.
3. **Reuse the user's signed-in session.** browser-use attaches to the system Chrome. The browser-use documentation reports that Chrome 136 and later block remote debugging of the *default* profile, so the practical design is a dedicated agent profile that the user signs into once, or a browser extension bridge (unverified against Chrome's own release notes).
4. **Navigate the provider's site:** search, open the title, and play.
5. **Localize the scene.** Streaming video is usually protected by DRM, and protected frames often capture as black, so frame matching through screenshots is unreliable. The robust route is subtitle text: match a quote from the edit's captions or comments against the provider's subtitle track or a subtitle source, then seek the player to that timestamp. (Hypothesis; to be validated.)
6. **Long-horizon control:** multiple tabs, memory of the plan, and verification after every step.

Required building blocks: DOM- and accessibility-tree page reading with secret masking, a web search tool, a persistent agent browser profile, a subtitle and transcript tool, player control through the browser protocol (direct commands before GUI), and task memory.

## Sources

- [vercel-labs/agent-desktop](https://github.com/vercel-labs/agent-desktop) · [README](https://raw.githubusercontent.com/vercel-labs/agent-desktop/HEAD/README.md) · [MarkTechPost coverage](https://www.marktechpost.com/2026/10/31/vercel-labs-agent-desktop-computer-use/)
- [lahfir/agent-desktop architecture](https://www.mintlify.com/lahfir/agent-desktop/advanced/architecture)
- [terminator-rs README](https://docs.rs/crate/terminator-rs/latest/source/README.md) · [lib.rs](https://lib.rs/crates/terminator-rs)
- [trycua/cua](https://github.com/trycua/cua) · [Cua Driver README](https://raw.githubusercontent.com/trycua/cua/main/libs/cua-driver/README.md) · [Inside Windows computer use](https://cua.ai/blog/inside-windows-computer-use)
- [UFO²: The Desktop AgentOS](https://arxiv.org/html/2504.14603v2) · [Hybrid GUI–API action layer](https://microsoft.github.io/UFO/ufo2/core_features/hybrid_actions) · [UFO³ README](https://raw.githubusercontent.com/microsoft/UFO/HEAD/README.md)
- [Agent S README](https://raw.githubusercontent.com/simular-ai/Agent-S/main/README.md) · [Agent S3 paper](https://arxiv.org/pdf/2510.02250v2) · [Sai on OSWorld 2.0](https://thenewstack.io/sai-agent-osworld-benchmark)
- [browser-use: real browser](https://docs.browser-use.com/customize/real-browser) · [browser-use: authentication](https://docs.browser-use.com/open-source/customize/browser/authentication)
- [UI-TARS-desktop vs OmniParser](https://osrepos.com/compare/bytedance-ui-tars-desktop-vs-microsoft-omniparser)
- [AntonKhakhalin/open-computer-use](https://github.com/AntonKhakhalin/open-computer-use) · [munim-computer-use](https://github.com/munimtechnologies/munim-computer-use)
- [Muesli-HQ/muesli-windows](https://github.com/Muesli-HQ/muesli-windows): `windows-native/Muesli.Windows.Platform/Services/ComputerUsePlannerService.cs`, `windows-native/Muesli.Windows.Core/Services/ComputerUseContracts.cs`
