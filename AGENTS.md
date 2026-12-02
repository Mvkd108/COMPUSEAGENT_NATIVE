# Agent rules

These rules apply to every agent and every person changing this repository. They are concrete: each one says what to do and how it is checked. The reasoning behind each rule lives in an ADR under `docs/adr/`.

## 1. Research before doing anything

Before writing or changing anything:

1. Read this file, `context/CURRENT.md`, `context/NEXT.md`, the ADRs that touch the area, and the code you will change.
2. Find out how open-source projects and platform owners already solve the problem. Start from `docs/research/open-source-computer-use.md`. For any Windows, macOS, or browser API call, read the vendor's API documentation rather than relying on memory.
3. Write down what you learned. Write non-trivial research up in `docs/research/<topic>.md`, with links to the sources. Write each decision up as an ADR.
4. Label every claim you could not verify as unverified. Never present a guess as a finding.

Skipping research is never a way to save time. If the research is impossible, for example because there is no network, say so in the change description.

ADR: `docs/adr/0003-research-before-change.md`.

## 2. No comments in source code

- Write no comments of any kind: line comments (`//`, `#`), block comments (`/* */`, `<# #>`), documentation comments (`///`, `/** */`), and XML comments (`<!-- -->`) are all banned, in code, build files, scripts, and configuration.
- Names, types, small functions, and tests carry the meaning. If code needs a comment to be understood, rename or restructure it.
- A non-obvious decision becomes an ADR in `docs/adr/`. The ADR names the code it governs; the code does not point back to it.
- A comment that excuses a hack is never allowed. Fix the hack, or delete the comment and file an issue that describes the hack.
- When porting code from another project, strip its comments. Turn its decision records into ADRs.
- Enforcement: `python3 scripts/comment_lint.py` ratchets against `.comment-baseline.json`. Counts may only go down. After you delete comments, run `python3 scripts/comment_lint.py --tighten` and commit the lower baseline. Never raise a baseline entry by hand. `--adopt` exists only for the first adoption of this rule on imported code, and requires an ADR.
- Exempt: `#!` shebang lines, and generated code under `bin/`, `obj/`, `target/`, and `node_modules/`.
- To repeat the cleanup, use the `/delete-comment` skill (`.claude/skills/delete-comment/SKILL.md`).

ADR: `docs/adr/0002-no-source-comments.md`.

## 3. Performance is measured and hill-climbed

The product must feel instant. Treat latency, bytes, and lag as tracked metrics, not impressions.

- The metrics, their definitions, and their budgets are in `docs/performance.md`. They are: step latency (split into observe, plan, act, and verify), end-to-end task latency, time to first action, bytes and tokens sent to the model per step, bytes over local IPC, process cold start, idle CPU, and resident memory.
- Every change to the observe → plan → act → verify path reports the affected metrics before and after, measured with the repository benchmark harness on the same machine.
- A regression needs an ADR that says why it is worth it. Without one, the change does not merge.
- Hill-climb: pick the worst metric against its budget, form a hypothesis, measure, keep the change only if the numbers improve, and repeat. Redesigning core infrastructure is allowed when the numbers prove it is faster overall.
- Only real measurements count. Never publish a number you did not measure.

ADR: `docs/adr/0004-performance-hill-climbing.md`.

## 4. Take what is good from open source, legally

- Ideas, designs, and protocols from any project are free to adopt. Record where they came from in `docs/research/`.
- Copy or port code only from projects licensed MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, or Zlib. Read the LICENSE file at the exact commit you copy from. Record the project, URL, commit, license, and the files you took in `THIRD-PARTY-NOTICES.md`.
- Never copy code from projects licensed GPL, LGPL, AGPL, SSPL, a non-commercial license, or no license at all.
- Model weights and datasets have their own licenses. Check each model or dataset card separately before shipping anything that depends on them.

ADR: `docs/adr/0005-learn-from-open-source.md`.

## 5. Product invariants

- Outcomes are exactly `committed`, `refused`, `failed`, and `indeterminate`. `committed` requires an `ExternalSideEffectObservation`. An OS or API success return is never proof.
- Model output is untrusted data. Validate every proposed action locally before running it. Actions that are destructive, external, financial, credential-related, or irreversible require user confirmation.
- Never type into or read password fields. Never write commands, typed values, page text, screenshots, or credentials to diagnostics.
- Target platforms are Windows and macOS (`docs/adr/0006-target-windows-and-macos.md`).

## 6. Verification

- Run the verification commands in `README.md`, `python3 scripts/comment_lint.py`, and `python3 -m unittest discover -s scripts/tests` before calling work done. Report the actual output.
- If a check cannot run in your environment, say which check, and why.
- Do not commit generated code, build output, or secrets.
