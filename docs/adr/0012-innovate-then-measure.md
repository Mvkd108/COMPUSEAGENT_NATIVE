# 0012. Innovate on every design, then let measurement decide

- Status: Accepted
- Date: 2026-12-03
- Governs: every non-trivial design: `AGENTS.md` §8

## Context

The owner asked that every part of the system come with genuinely innovative solutions, not just the first conventional one. Research (§1) reliably finds the conventional answer; on its own it does not produce a better one. Innovation without measurement, though, produces novelty that is not better.

## Decision

Every non-trivial design names its conventional baseline, generates at least two unconventional candidates aimed at a 2× or better change in a tracked metric, ranks them on evidence, and prototypes the top one when that is cheap. A candidate is adopted only when measurement shows it wins, without lowering `success_rate` or weakening a product invariant. ADRs record both the conventional and the innovative options.

## Consequences

- Design work takes a little longer, and the project accumulates a list of measured bets instead of default choices.
- Ideas that need data the project cannot yet collect, such as live model runs, stay proposals with a stated measurement plan.

## Alternatives considered

- Innovation as a goal in itself. Rejected: unmeasured novelty can regress speed, cost, or safety.
- Conventional solutions only. Rejected by the owner.
