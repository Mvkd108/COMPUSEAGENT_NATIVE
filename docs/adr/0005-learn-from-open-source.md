# 0005. Take what is good from open source, legally

- Status: Accepted
- Date: 2026-12-02
- Governs: adopting ideas or code from other projects; `THIRD-PARTY-NOTICES.md`
- Supersedes: the 2026-08-15 decision "Independent product, not a CUA fork" in `context/DECISIONS.md`

## Context

The 2026-08-15 decision banned copying, referencing, or integrating CUA. The goal is now to be the best open-source computer-use agent, which means learning from every strong project, CUA included (`docs/research/open-source-computer-use.md`).

## Decision

- Adopt ideas, designs, and protocols from any project, and record where each came from.
- Copy or port code only under MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, or Zlib, after reading the LICENSE at the exact commit used. Record the project, URL, commit, license, and files in `THIRD-PARTY-NOTICES.md`.
- Never copy GPL, LGPL, AGPL, SSPL, non-commercial, or unlicensed code.
- Check model and dataset licenses separately from code licenses.
- Ported code follows every rule in `AGENTS.md`, including the comment ban.

## Consequences

- The product remains independent: borrowed code is attributed, owned, and tested here.
- The README's "CUA is independent software" constraint is replaced by this ADR.

## Alternatives considered

- Keep the ban. Rejected: it excludes useful MIT-licensed prior art, such as Cua Driver's background input.
- Fork a leading project. Rejected for now: no single project combines cross-platform accessibility-first control, verified outcomes, and the safety model this product needs.
