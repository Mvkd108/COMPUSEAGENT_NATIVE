# Agent engine: observation, loop, and injection resistance

Researched 2026-12-02 for the `compuse-agent` crate (`docs/adr/0009-agent-engine.md`), under `AGENTS.md` §1.

Every source below was opened. Pages for long papers were partly read verbatim and partly through a model-extracted summary of the remaining text. Numbers obtained that way are marked **[extracted]** and must be checked against the paper before being quoted elsewhere.

## Questions

1. How should an observation reference UI elements so a model can act on them reliably?
2. How should the observe → plan → act loop be structured, and how many actions should one model call propose?
3. How should an agent that reads untrusted screen content resist indirect prompt injection?
4. Which platform facts constrain element identity and observation cost?

## Sources

| Ref | Source |
| --- | --- |
| [OSWorld] | Tianbao Xie, Danyang Zhang, Jixuan Chen, et al. *OSWorld: Benchmarking Multimodal Agents for Open-Ended Tasks in Real Computer Environments.* arXiv:2404.07972, v2, 2024. https://arxiv.org/abs/2404.07972 |
| [WAA] | Rogerio Bonatti, Dan Zhao, Francesco Bonacci, et al. *Windows Agent Arena: Evaluating Multi-Modal OS Agents at Scale.* arXiv:2409.08264, v2, 2024. https://arxiv.org/abs/2409.08264 |
| [UFO2] | Chaoyun Zhang, He Huang, Chiming Ni, et al. *UFO2: The Desktop AgentOS.* arXiv:2504.14603, v2, 2025. https://arxiv.org/abs/2504.14603 |
| [SoM] | Jianwei Yang, Hao Zhang, Feng Li, et al. *Set-of-Mark Prompting Unleashes Extraordinary Visual Grounding in GPT-4V.* arXiv:2310.11441, v2, 2023. https://arxiv.org/abs/2310.11441 |
| [ReAct] | Shunyu Yao, Jeffrey Zhao, Dian Yu, et al. *ReAct: Synergizing Reasoning and Acting in Language Models.* ICLR 2023, arXiv:2210.03629, v3. https://arxiv.org/abs/2210.03629 |
| [OS-Atlas] | Zhiyong Wu, Zhenyu Wu, Fangzhi Xu, et al. *OS-ATLAS: A Foundation Action Model for Generalist GUI Agents.* arXiv:2410.23218, v1, 2024. https://arxiv.org/abs/2410.23218 (abstract only) |
| [Greshake] | Kai Greshake, Sahar Abdelnabi, Shailesh Mishra, et al. *Not what you've signed up for: Compromising Real-World LLM-Integrated Applications with Indirect Prompt Injection.* arXiv:2302.12173, v2, 2023. https://arxiv.org/abs/2302.12173 |
| [AgentDojo] | Edoardo Debenedetti, Jie Zhang, Mislav Balunović, et al. *AgentDojo: A Dynamic Environment to Evaluate Prompt Injection Attacks and Defenses for LLM Agents.* NeurIPS 2024 D&B, arXiv:2406.13352, v3. https://arxiv.org/abs/2406.13352 |
| [Patterns] | Luca Beurer-Kellner, Beat Buesser, Ana-Maria Creţu, et al. *Design Patterns for Securing LLM Agents against Prompt Injections.* arXiv:2506.08837, v3, 2025. https://arxiv.org/abs/2506.08837 |
| [CaMeL] | Edoardo Debenedetti, Ilia Shumailov, Tianqi Fan, et al. *Defeating Prompt Injections by Design.* arXiv:2503.18813, v2, 2025. https://arxiv.org/abs/2503.18813 |
| [UIA-props] | Microsoft. *Automation Element Property Identifiers.* https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-automation-element-propids |
| [UIA-cache] | Microsoft. *Caching UI Automation Properties and Control Patterns.* https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-cachingforclients |
| [UIA-patterns] | Microsoft. *UI Automation Control Patterns Overview.* https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-controlpatternsoverview |
| [agent-desktop] | Vercel Labs. *agent-desktop* README and LICENSE (Apache-2.0), default branch, read 2026-12-02. https://github.com/vercel-labs/agent-desktop |
| [Muesli] | Muesli-HQ. `muesli-windows`, `ComputerUsePlannerService.cs`, `ComputerUsePlanValidator.cs`, `ComputerUseTraceStore.cs`, MIT, default branch, read 2026-12-02. https://github.com/Muesli-HQ/muesli-windows |

## Findings

### Q1. Referencing elements

- [OSWorld] reports that the best model solved 12.24% of tasks, against 72.36% for humans, "primarily struggling with GUI grounding and operational knowledge". It also says agents "struggle to ground on screenshots to predict precise coordinates". Comparing observation types [extracted]: for GPT-4o, accessibility tree 11.36%, screenshot 5.03%, screenshot plus tree 11.21%, Set-of-Mark 4.59%. The paper notes the effect "varies across models".
- [OSWorld] [extracted]: the raw accessibility tree in XML "contains millions of tokens". The authors filter by tag, visibility, availability, and presence of text, keep tag, name, text, position, and size, and observe that "even just the leaf nodes can have tens of thousands of tokens".
- [WAA] (abstract): Navi reaches 19.5% against 74.5% for unassisted humans. [extracted]: the model grounds actions through element IDs, built from the UIA tree and pixel detectors; its own prompt calls absolute coordinate moves "highly innacurate", and uses them only as a fallback. With OmniParser plus UIA candidates, success was 19.5%; without UIA, 12.5%.
- [UFO2] (abstract): "A hybrid control detection pipeline fuses Windows UI Automation (UIA) with vision-based parsing." [extracted]: UIA controls are filtered by visibility and enabled state, and vision detections that overlap a UIA control by more than 10% IoU are discarded. Success on WAA with GPT-4o was 23.4% with UIA only and 26.6% hybrid.
- [SoM]: marks overlaid on an image let a vision model refer to regions by label. The paper reports no GUI benchmark numbers.
- [agent-desktop]: every interactive element gets a ref scoped to its snapshot, `@<snapshot_id>:e<N>`. A bare ref is rejected. If the UI changed, actions return `STALE_REF` or `AMBIGUOUS_TARGET`, and the agent must take a new snapshot. Snapshots can be limited to interactive elements (`-i`), and a skeleton mode exists for dense apps. Actions include click, type, set-value, focus, select, toggle, check, expand, collapse, scroll, and scroll-to.
- [Muesli]: elements with no AutomationId, or with duplicate AutomationIds, are dropped, and names are never sent. This is why its planner was blind in Chromium and Electron apps (`docs/research/open-source-computer-use.md`).

### Q2. Loop structure

- [ReAct]: interleaving reasoning traces with actions lets the model "induce, track, and update action plans as well as handle exceptions". On ALFWorld and WebShop it gains 34 and 10 points of absolute success over imitation and reinforcement-learning baselines.
- [OSWorld] [extracted]: a longer text history of earlier steps improves performance, at a cost in context length.
- [UFO2] [extracted]: one model call predicts several likely actions; three in the example. UIA re-checks that each target is still enabled and visible before acting, and the run stops early when a check fails. The number of steps fell (WAA: 10.00 → 8.78; OSWorld-W: 13.30 → 7.40) while success stayed level or rose (WAA 23.4% → 23.4%; OSWorld-W 22.4% → 24.5%). Model inference takes about 10 s per call, so steps saved dominate latency.
- [Muesli]: plans exactly one action per observation, re-observes before acting, and stops on any change. This is safe, but costs a model round trip for every action.

### Q3. Injection resistance

- [Greshake]: retrieved content blurs "the line between data and instructions". Text on a web page reached Bing Chat through the browser sidebar. The paper reports no complete mitigation.
- [AgentDojo] (abstract): attacks succeed against the best agents in "less than 25%" of cases, and a secondary detector reduces that to 8%. [extracted] With GPT-4o, attack success fell from 57.69% to 41.65% with delimiting, 27.82% with prompt repetition, 7.95% with a detector (at a large utility loss), and 6.84% with tool filtering. The tables are internally inconsistent: Table 3 gives 47.69% where Table 5 gives 57.69%.
- [Patterns]: "once an LLM agent has ingested untrusted input, it must be constrained so that it is impossible for that input to trigger any consequential actions". The paper names six patterns: action-selector, plan-then-execute, LLM map-reduce, dual LLM, code-then-execute, and context-minimization. It recommends sandboxing and user confirmation as baselines, but warns that confirmation suffers from "tired or overloaded human verifiers". It gives no guidance specific to computer use.
- [CaMeL] (abstract): separating control flow from data flow, with capabilities on values, solves 77% of AgentDojo tasks with provable security, against 84% undefended. [extracted] It costs about 2.8 times the tokens. It excludes attacks that only change text shown to the user.
- None of the four papers gives a defense designed for GUI agents. A GUI agent must read untrusted content to decide where to click, which rules out a pure plan-then-execute design.

### Q4. Platform facts

- [UIA-props]: AutomationId "should be unique among sibling elements, but not necessarily unique across the entire desktop". It "is not mandatory" and "is not guaranteed to be stable across different releases or builds". RuntimeId is "unique on the desktop", "can be reused over time", and "should be treated as an opaque value and used only for comparison". Name "cannot be used as a unique identifier among siblings".
- [UIA-cache]: reading properties one at a time "requires a cross-process call for each property". A cache request fetches all requested properties for all requested elements "with a single method call". The cache "is valid only as long as nothing changes in the UI".
- [UIA-patterns]: the action-relevant patterns are Invoke, Value, Toggle, ExpandCollapse, SelectionItem, Scroll, ScrollItem, Text, and RangeValue, and "some controls do not always support the same set of control patterns".
- macOS AX: Apple's `AXUIElement.h` page rendered no readable body, and the `NSAccessibility` identifier page returned 404. **Open:** element identity and action semantics on macOS still need an authoritative source, such as the SDK headers, before the macOS backend is written.

## Adopted

1. **Snapshot-scoped refs**, as in [agent-desktop]: the engine numbers the elements of each snapshot `e1…eN`, and a plan must name the snapshot it read. Refs are never reused across snapshots.
2. **Element identity is the backend's opaque handle, compared only for equality**, as [UIA-props] says RuntimeId is to be used. AutomationId is optional context, never identity, and an element without one is not dropped. This fixes [Muesli]'s blindness.
3. **Filtered, budgeted text observation**: role, name, state, and available actions; only interactive or named elements; a hard element and character budget, dropping non-interactive labels first ([OSWorld]).
4. **Up to three actions per model call**, each re-checked before it runs: the target's handle must resolve in a fresh snapshot, and the target must still be enabled. Otherwise the batch stops and the agent replans ([UFO2]).
5. **History**: a compact record of earlier actions and their outcomes accompanies each request ([ReAct], [OSWorld]).
6. **Structural defenses that never depend on the model** ([Patterns]):
   - Every untrusted string is escaped as JSON, so screen text cannot forge observation structure.
   - Risk is derived locally from the action and its target; the model is never asked for it.
   - The application allowlist and password-field rules are enforced outside the model.
   - Confirmation is reserved for consequential actions, to limit verifier fatigue.
7. **Delimiting is not a security boundary.** It reduced attack success only from 57.69% to 41.65% [AgentDojo, extracted]. JSON escaping is adopted for structural integrity, not as an injection defense.
8. **Measured cost**: the observation's byte size is a tracked metric (`docs/performance.md`).

## Rejected, for now

- **Screenshots and coordinate actions in v1.** [OSWorld] and [WAA] report worse grounding from coordinates. Vision fusion ([UFO2]) is planned as a later module for apps that draw their own controls.
- **CaMeL-style data-flow tracking.** GUI tasks require the planner to read screen content, and the cost is about 2.8 times the tokens. Revisit for the browser module, where structured data exists.
- **Asking the model for an action's risk** ([Muesli] did, then took the maximum with a local estimate). A model under injection controls its own answer, so local derivation alone is used.

## Open

- macOS AX identity and actions (see Q4).
- Verifying whether a task succeeded. The engine can observe that an action had an effect, but not that the user's goal was met. Task-level verifiers are future work, so a run whose final action was not observed to take effect ends `indeterminate`.
- Prompt-injection evaluation specific to GUI agents. No benchmark from these sources covers it, so the engine's defenses are untested against real attacks.
