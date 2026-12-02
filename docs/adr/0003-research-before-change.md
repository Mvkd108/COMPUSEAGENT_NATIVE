# 0003. Research before every change

- Status: Accepted
- Date: 2026-12-02
- Governs: every change to this repository

## Context

Computer-use automation is a crowded field with fast-moving prior art (`docs/research/open-source-computer-use.md`), and platform APIs (UI Automation, AX, CDP) have sharp edges that memory gets wrong. Re-deriving a known solution, or shipping a remembered API detail without checking it, wastes time and introduces bugs.

## Decision

Before designing or changing anything, an agent reads the repository context and the relevant ADRs, then does targeted research on the question the step raises. Sources are consulted in order of authority:

1. specifications and vendor documentation;
2. research papers and their benchmarks;
3. authoritative books;
4. source code of leading open-source projects;
5. blogs and forums, used only as a last resort or to find better sources.

Every source is opened and cited precisely, and no citation is invented. Findings go to `docs/research/`, recording what was adopted, what was rejected, and what remains open. Claims that could not be verified are labeled as unverified.

Amended 2026-12-02 at the owner's request: research must be targeted at the problem at hand and grounded in top papers, books, and primary sources, not general surveys or secondary write-ups.

## Consequences

- Changes cite the research they rely on.
- `docs/research/` grows into the project's map of prior art.

## Alternatives considered

- Research only for large changes. Rejected: small API-level changes are where remembered details fail most often.
