# Output where the user already looks (idea 10)

## Question

How can the companion's nudges reach the user without a new app to check, and without weakening the confirmation rules for external and destructive actions?

## Sources

1. **MCP client research**, `docs/research/mcp-client.md`, and ADR 0023.
   - Tool annotations default to `readOnlyHint` false, `destructiveHint` true and `openWorldHint` true. That note records them as a summary, unverified verbatim.
   - The adopted policy is: untrusted servers are treated as destructive and open-world; annotations are believed only for servers the user trusted; and write tools are confirmed "unless the user allows them".
2. **AGENTS.md §6.** Destructive, external, financial, credential and irreversible actions need confirmation.
3. **Roadmap idea 10** (`docs/product/roadmap-100x.md`): "Output goes where the user already looks: mail drafts, notes, a message to themselves."

No new external source was needed. The question is one of policy over components that are already researched.

## What we adopt

- **The destination is one MCP tool the user names**, such as `create_draft` or `create_note`, with the argument names for title and body. Any MCP server works, so no connector is hard-coded.
- **A digest per review batch.** One line per nudge, newlines collapsed, at most 4,000 characters, with a "more in compuse" tail.
- **Rule for writing without a prompt.** A digest is written without asking only when all three hold:
  - the user trusted the server (`--trust`);
  - the user named this exact tool;
  - the tool declares itself non-destructive and closed-world.

  Naming the tool and trusting the server is the user's allowance that ADR 0023 requires. Anything else asks every time: no annotations, open-world (it may reach people), destructive, or an untrusted server. A declined or failed write is not marked as done.
- **No resend of an identical digest.** A fingerprint of the last delivered body is kept in memory only.

## Rejected

- **A compuse app or tray window**: the "new app to check" that idea 10 removes.
- **Confirm every write**: one prompt per digest would replace a glance with a decision. It is kept for every tool that is not a closed-world, non-destructive write.
- **Send a message to the user through a messaging tool**: such tools are open-world, so they ask each time. Allowed, but not prompt-free.

## Measured

- Fake-server tests:
  - a draft is written without a prompt;
  - an identical digest is skipped;
  - a changed one is written again;
  - an untrusted server, an open-world tool and a tool without annotations each ask once and write nothing when declined;
  - a failed write is retried.
- A simulated day of 40 reviews, with three requests arriving: 3 reviews had news and 3 drafts were written. Here the companion's own review already avoids repeats.
- "Time to see a result" needs a live mailbox and a person. It is not measured.

## Open

- Live trial against a real mail or notes MCP server: owner's machine.
- Connectors for closing items from external state, such as a merged pull request.
