# 0003. Research before every change

- Status: Accepted
- Date: 2026-12-02
- Governs: every change to this repository

## Context

Computer-use automation is a crowded field with fast-moving prior art (`docs/research/open-source-computer-use.md`), and platform APIs (UI Automation, AX, CDP) have sharp edges that memory gets wrong. Re-deriving a known solution, or shipping a remembered API detail without checking it, wastes time and introduces bugs.

## Decision

Before designing or changing anything, an agent reads the repository context and the relevant ADRs, surveys prior art and vendor documentation, and writes non-trivial findings to `docs/research/`, with sources. Claims that could not be verified are labeled as unverified.

## Consequences

- Changes cite the research they rely on.
- `docs/research/` grows into the project's map of prior art.

## Alternatives considered

- Research only for large changes. Rejected: small API-level changes are where remembered details fail most often.
