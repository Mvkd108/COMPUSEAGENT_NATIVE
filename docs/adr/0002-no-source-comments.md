# 0002. No source comments, enforced by a ratchet

- Status: Accepted
- Date: 2026-12-02
- Governs: every tracked file that `scripts/comment_lint.py` scans

## Context

Comments in agent-written code fall into four kinds:

- **Tautology:** repeats what the code already shows.
- **Excuse:** lets a hacky implementation through. The hack, and the excuse, then get copied elsewhere.
- **Stale:** describes code that has since changed.
- **Decision record:** documents a real, non-obvious decision.

Only decision records carry value, and they belong in ADRs, where they can be reviewed and superseded.

## Decision

- No comments of any kind in source, build, script, or configuration files.
- `scripts/comment_lint.py` finds comments with a small lexer for each language family. It ignores `//` and `#` that appear inside strings. It supports C-like languages (C#, Rust, Protobuf, TypeScript, Swift, Go, C/C++, Java, Kotlin), hash-comment files (Python, shell, PowerShell, TOML, YAML, `.gitignore`, `.gitattributes`, `.editorconfig`), and XML (MSBuild, XAML, plist, HTML).
- `.comment-baseline.json` maps each file to the number of comment lines it is allowed. The check fails when a file exceeds its allowance. It also fails when a file has fewer comments than its allowance, until `--tighten` locks in the lower count. Counts therefore only move down.
- `--adopt` records the current counts. It is used only when first applying the rule to imported code, and only together with an ADR.
- The `/delete-comment` skill repeats the cleanup: categorize each comment, delete tautologies and stale comments, file issues for excuses, and move decision records into ADRs.

## Consequences

- On adoption (2026-12-02) this repository had no code comments, only four tautological `.gitignore` section headers. They were deleted, and the baseline starts empty.
- Code ported from Muesli or from open-source projects must be stripped of comments. A survey of `Muesli-HQ/muesli-windows` on 2026-12-02 found 8,925 comment lines in 461 files, 8,796 of them on lines that contain nothing else.
- The lexer is heuristic. It does not parse JavaScript regex literals or interpolated strings nested inside interpolations. A misdetection is fixed in the lexer and its tests, never by adding the file to the baseline.

## Alternatives considered

- Roslyn analyzers or Clippy lints. Rejected: each covers one language, and the ban applies to every file type.
- A hard ban with no baseline. Rejected: it blocks importing existing code in stages.
