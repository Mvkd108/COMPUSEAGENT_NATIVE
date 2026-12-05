# Architecture decision records

Each ADR records one decision. The decision says what was chosen and what it governs, and the record keeps the context, the consequences, and the alternatives considered. ADRs replace source comments that would otherwise explain a decision (`0002`).

| ADR | Title | Status |
| --- | --- | --- |
| [0001](0001-record-decisions-as-adrs.md) | Record decisions as ADRs | Accepted |
| [0002](0002-no-source-comments.md) | No source comments, enforced by a ratchet | Accepted |
| [0003](0003-research-before-change.md) | Research before every change | Accepted |
| [0004](0004-performance-hill-climbing.md) | Measure and hill-climb performance | Accepted |
| [0005](0005-learn-from-open-source.md) | Take what is good from open source, legally | Accepted; supersedes the 2026-08-15 "no CUA" decision |
| [0006](0006-target-windows-and-macos.md) | Target Windows and macOS | Accepted |
| [0007](0007-core-language.md) | Core implementation language: Rust | Accepted |
| [0008](0008-think-before-every-step.md) | Think before every step | Accepted |
| [0009](0009-agent-engine.md) | Platform-neutral agent engine | Accepted |
| [0010](0010-windows-backend.md) | Windows backend over UI Automation | Accepted |
| [0011](0011-anthropic-planner.md) | Anthropic planner over raw HTTP | Accepted |
| [0012](0012-innovate-then-measure.md) | Innovate on every design, then let measurement decide | Accepted |
| [0013](0013-open-model-planner.md) | OpenAI-compatible planner for open and hosted models | Accepted |
| [0014](0014-evaluation-harness.md) | Evaluation harness with simulated apps and ground-truth checks | Accepted |
| [0015](0015-command-line-tool.md) | `compuse` command-line tool | Accepted |
| [0016](0016-browser-backend.md) | Browser backend over the Chrome DevTools Protocol | Accepted |
| [0017](0017-macos-backend.md) | macOS backend over the Accessibility API | Accepted |
| [0018](0018-navigation.md) | Navigation between allowlisted sites | Accepted |
| [0019](0019-muscle-memory.md) | Muscle memory: verified recipe replay | Accepted |
| [0020](0020-ctrl-c-cancellation.md) | Ctrl+C cancels a run, twice stops the process | Accepted |
| [0021](0021-session-switchboard.md) | Session switchboard from agent hooks | Accepted |
| [0022](0022-companion-base-layer.md) | Companion base layer: observations, world model, detectors, attention | Accepted |
| [0023](0023-mcp-client.md) | MCP client with a fail-closed tool gate | Accepted |
| [0024](0024-delegation-executors.md) | Delegation executors: the user's own agents, draft-only | Accepted |
| [0025](0025-scripted-days-and-attention-timing.md) | Scripted-day evaluation and attention timing | Accepted |
| [0026](0026-mcp-tools-in-the-agent.md) | MCP tools in the agent's action space | Accepted |
| [0027](0027-observer-pipeline.md) | Observer pipeline: consent, diff and debounce before the companion | Accepted |
| [0028](0028-windows-uia-watcher.md) | Windows watcher: UIA event handler group feeding the observer pump | Accepted |
| [0029](0029-macos-ax-watcher.md) | macOS watcher: one AXObserver per app on its own run loop | Accepted |
| [0030](0030-companion-watch-command.md) | `compuse companion watch`: consent per run, memory only | Accepted |
| [0031](0031-cheap-model-frontier-plan.md) | Goal: 80–90% on OSWorld-Verified with a cheap model; the plan | Proposed |
| [0032](0032-roadmap-100x.md) | Twelve ideas for a 100× product, in dependency order | Accepted |
| [0033](0033-goals-as-end-states.md) | Goals as observable end states: local check, early commit, no false done | Accepted |
| [0034](0034-receipts-and-track-record.md) | Hash-chained receipts; track record shown at confirmation; earned autonomy awaits an owner decision | Accepted |
| [0035](0035-recipe-templates.md) | Verified recipes generalise by slot (quoted or typed values), still verified at replay | Accepted |
| [0036](0036-change-observations.md) | Change observations over one conversation with stable refs (opt-in) | Accepted |
| [0037](0037-interruption-value.md) | Interruptions priced by learned value per sender; security alerts exempt | Accepted |
| [0038](0038-hardest-task-fixes.md) | Hardest-task fixes: cue-less times, partial deliveries, jobs, follow-ups, bill notice, prepare steps, card fields secret | Accepted |
| [0039](0039-element-selection.md) | Element selection: top 60 elements by task relevance, with a show action that reveals everything | Accepted (opt-in) |
| [0040](0040-frontier-escalation.md) | Cheap planner escalates a step to a frontier planner when a local check fails | Accepted (opt-in) |
| [0041](0041-atspi-backend.md) | Linux backend over AT-SPI with a concurrent, level-at-a-time walk | Accepted |
| [0042](0042-workplace-eval-tasks.md) | Form, spreadsheet and two-window eval tasks; label neighbour in the selector | Accepted |
| [0043](0043-assistant-contracts.md) | Contracts between assistants: iTIP verbs, one line in the message, checked acceptance | Accepted |
| [0044](0044-outbox.md) | Outbox: nudges written through one user-named MCP tool | Accepted |

Decisions made before 2026-12-02 are in `context/DECISIONS.md` and remain in force unless an ADR supersedes them.

## Template

Copy this into `NNNN-short-title.md`, using the next free number.

```markdown
# NNNN. Title

- Status: Proposed | Accepted | Superseded by NNNN
- Date: YYYY-MM-DD
- Governs: paths, types, or processes this decision constrains

## Context

## Decision

## Consequences

## Alternatives considered
```
