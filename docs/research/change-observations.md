# Sending only what changed (idea 2)

Date: 2026-12-04. Decision record: `docs/adr/0036-change-observations.md`.

## Question

After the first step, can the planner be sent only the elements that changed, without the model acting on the wrong element and without losing success?

## Sources

| Key | Source | Opened |
|---|---|---|
| [CACHE] | Anthropic, Claude API reference bundled with Claude Code 2.1.336, `shared/prompt-caching.md` (sections "API reference", "Multi-turn conversations", "Automatic vs explicit breakpoints", "Verifying cache hits") | Yes, 2026-12-04 |
| [THREAD] | Same bundle, `shared/message-threads.md` | Yes, 2026-12-04 |
| [ENGINE] | `crates/compuse-agent` request and observation code, this repository | Yes |

No paper was found or opened on diff-based accessibility observations for agents. The design below is our own and **unverified** against any published result.

## What the sources say

- **[CACHE]**
  - Caching is a prefix match.
  - Top-level `"cache_control": {"type": "ephemeral"}` places the breakpoint automatically on the last cacheable block, and is "the right default for multi-turn conversations".
  - The minimum cacheable prefix is 512 tokens on current models.
  - Cache reads cost about 0.1× the base input price (0.05× on Claude Opus 5.5 and Sonnet 5.5). The 5-minute cache write costs 1.25×.
  - Hits are reported in `usage.cache_read_input_tokens`.
- **[THREAD]** Message threads (beta `message-threads-2026-08-12`) keep the conversation on the server, so "each later request sends only the new messages".
  - Threads are best-effort: plan for them to expire 5 minutes after the last stored response.
  - They "are not ZDR eligible", and need a replay path on `thread_not_found`.

## What we adopt

- **Stable refs within a run.** An element keeps its `eN` for as long as its platform handle stays the same, so a ref the model saw three steps ago still names the same element.
- **One conversation per run.** The first request is unchanged. Each later request holds:
  - the history entries since the last reply;
  - the snapshot header;
  - removed refs;
  - added or changed lines, each anchored after the ref of the previous element.
  - Elements that are not listed are unchanged.
- **Fall back to a full observation when:**
  - the application changed;
  - unchanged elements changed order;
  - the change list would not be smaller than the full observation;
  - or after 8 turns.
- **Earlier turns are resent.** Claude requests carry top-level automatic caching. OpenAI-compatible requests send the same message list.
- **Off by default** (`with_change_observations`, `compuse eval --observe-changes`) until a live run measures `success_rate` and cache hits.

## Rejected or deferred

- **Message threads.** They would shrink bytes on the wire too, but they are beta and not ZDR-eligible, and they need a replay path. Deferred until the conversation path is measured live.
- **Stateless "surprise only" requests.** A stateless request cannot refer to what the model saw earlier, so the model would lose the unchanged elements. Rejected.
- **Renumbering refs every snapshot, as before.** A delta would then point unchanged elements at shifted numbers, and the model would act on the wrong element. Rejected for this mode.

## Open

- Live `success_rate` with change observations, and `cache_read_input_tokens` per step. Needs a paid run.
- The model's own prediction of the expected change, which the roadmap's name promises, is not built. The engine's local effect check (ADR 0019) plays that role today.
