# 0008. Think before every step

- Status: Accepted
- Date: 2026-12-02
- Governs: every step of every change: `AGENTS.md` §2

## Context

Rule §1 (research) makes agents find out what is already known. It does not make them reason about each individual step. During the Rust port (2026-12-02), two steps were taken from memory instead of being checked:

- The `prost-build` and `protoc-bin-vendored` calls were written without reading those crates' docs. They compiled, but by luck.
- The equivalence of whitespace handling between .NET and Rust was left as "unverified" when it could have been checked.

Neither caused a defect, but both show that the steps which look trivial are the ones that get skipped.

## Decision

Before every step, trivial or important, the agent states the goal, its assumptions (verified separately from remembered), the failure modes, the alternatives for any decision that is not forced, and how it will check the result. After the step, it compares the result with what it expected and investigates any surprise. Written depth scales with the step's importance. Important steps record their reasoning in the change description or an ADR.

## Consequences

- Remembered API details are verified against documentation or source before they are relied on.
- Change descriptions name the assumptions verified and the alternatives rejected.
- Steps take slightly longer, and the rework from wrong assumptions goes down.
- The two gaps from the port were closed: the whitespace sets were compared exhaustively (see ADR 0007), and the crate APIs were checked against their source.

## Alternatives considered

- Think hard only for important steps. Rejected: deciding what counts as important is itself the judgment that fails.
- A fixed checklist file per change. Rejected: it becomes boilerplate. The five points are short enough to apply inline.
