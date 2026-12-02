# 0001. Record decisions as ADRs

- Status: Accepted
- Date: 2026-12-02
- Governs: `docs/adr/`

## Context

Decisions were recorded in `context/DECISIONS.md` as a running log, and in other projects they often end up in code comments. Comments drift away from the code they describe, and they cannot be reviewed as decisions.

## Decision

Every non-obvious decision is written as a numbered ADR under `docs/adr/`, using the template in `docs/adr/README.md`. Each ADR names what it governs. To supersede an ADR, change its status and link the replacement; do not delete it.

## Consequences

- Decision records found in comments move into ADRs (`0002`).
- `context/DECISIONS.md` is frozen history. New decisions go only into ADRs.

## Alternatives considered

- Keep the decision log. Rejected: entries cannot be referenced individually or superseded cleanly.
