# 0044. Outbox: nudges written through one user-named MCP tool

- Status: Accepted.
- Date: 2026-12-05.
- Governs:
  - `crates/compuse-outbox`: `Destination`, `Digest`, `Outbox`, `Delivery`.
  - `compuse companion watch --outbox-tool/--outbox-title/--outbox-body` (`crates/compuse-cli/src/watch.rs`).
  - `follow` now hands each review batch to its caller.
- Research: `docs/research/outbox.md`.

## Context

Roadmap idea 10: no interface of its own. Nudges printed in a terminal are a new place to check.

## Decision

- **Destination.** The user names one MCP tool and the argument names for title and body. Each review batch with nudges becomes one digest.
- **Gate.** Every digest goes through the ADR 0023 gate. The outbox writes without a prompt only for a trusted server's tool that declares itself non-destructive and closed-world. That is a write into the user's own space, which §6 does not list as needing confirmation. Every other verdict asks the user or refuses.
- **Repeats.** An identical digest is not written twice. Failures and declines leave the digest pending.
- **Privacy.** Nothing about the digest goes to diagnostics. Delivery status lines carry counts and reasons only.

## Measurement

- 5 outbox tests (gate paths, dedup, retry, digest limits).
- A simulated day: 3 drafts for 3 reviews that had news.
- Prompts per digest: 0 for a trusted draft tool. Without the rule it would be 1 (ADR 0023's default for write tools).
- Wall-clock time to see a result: not measurable without a live mailbox.

## Consequences

- With an outbox, nudges also land in the user's mail or notes, not just the terminal.
- A trusted server that mislabels a sending tool as closed-world would bypass the prompt. Trust is per server and explicit (`--trust`), as in ADR 0023, and the user names the tool.

## Alternatives considered

- **Own app or tray** (conventional): a new place to look. Rejected by idea 10.
- **Confirm every digest**: safe, but turns a glance into a decision. Kept for every tool outside the rule above.
- **Hard-coded mail, notes or chat connectors**: they tie the product to vendors. Any MCP server is used instead.
