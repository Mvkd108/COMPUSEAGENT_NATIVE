# Agent rules

These rules apply to every agent and every person changing this repository. They are concrete: each one says what to do and how it is checked. The reasoning behind each rule lives in an ADR under `docs/adr/`.

## 1. Research before doing anything

Research is targeted: it answers the specific question raised by the step at hand, not the topic in general. Before writing or changing anything:

1. Read this file, `context/CURRENT.md`, `context/NEXT.md`, the ADRs that touch the area, and the code you will change.
2. State the question this research must answer, for example "How should observations reference UI elements so a model can act on them reliably?" or "How do agents resist prompt injection from page content?"
3. Consult the best sources for that question, in this order of authority:
   1. **Specifications and vendor documentation.** Microsoft UI Automation and Win32 docs, Apple Accessibility and AppKit docs, the Chrome DevTools Protocol, the W3C ARIA and WCAG specs, RFCs, and the documentation or source code of every library used, at the version used.
   2. **Research papers.** Peer-reviewed papers and leading preprints, together with their benchmarks: for computer-use agents, OSWorld, WindowsAgentArena, ScreenSpot, Mind2Web, WebArena, and the papers behind UFO, Agent S, UI-TARS, OmniParser, and Set-of-Mark prompting; for safety, the prompt-injection literature. Prefer the latest version of a paper and its published results.
   3. **Authoritative books.** Standard references for the area, for example Brendan Gregg's *Systems Performance* for performance work, or the Rust reference and Rustonomicon for language questions.
   4. **Source code of leading open-source projects** (`docs/research/open-source-computer-use.md`).
   5. **Blog posts, talks, and forums.** Use these only to find better sources, or when nothing above covers the question.
4. Read the source itself, not a summary of it. Cite each one precisely: title, authors or owner, year, version, and a link. Never cite a source you have not opened. Never invent a citation.
5. Write down what you learned in `docs/research/<topic>.md`: the question, the sources, what each one says, what we adopt or reject and why, and what remains open. Write decisions up as ADRs, which cite the research.
6. Label every claim you could not verify as unverified. Never present a guess as a finding. When sources disagree, record the disagreement and say which source you followed.

Skipping research is never a way to save time. If research is impossible, for example because there is no network, say so in the change description.

ADR: `docs/adr/0003-research-before-change.md`.

## 2. Think before every step, trivial or important

Research tells you what is known. Thinking applies it to the step in front of you. No step is too small for this: most bugs come from steps that looked trivial.

Before each step (an edit, a command, a dependency, an API call, a commit):

1. **Goal.** State in one line what this step must achieve and how it serves the task.
2. **Assumptions.** List what you are relying on. Separate what you have verified (read in code, docs, or output) from what you remember. Anything remembered about an API, a crate, a platform behavior, or the existing code must be checked before you rely on it.
3. **Failure modes.** Ask what could go wrong: edge cases, ordering, encodings, platform differences, security, performance, and what breaks downstream if this is wrong.
4. **Alternatives.** For any decision that is not forced, consider at least two options, and pick one for a stated reason. If the decision is non-obvious, write it up as an ADR.
5. **Check.** Decide in advance how you will know the step worked: a test, an exact expected output, or a measurement.

After each step, compare the result with what you expected. A surprise means your understanding was wrong. Stop and work out why before continuing, even when the surprise is a success you did not expect.

How much to write scales with the step. A trivial step gets one line per point. An important step (a public API, a contract, a safety rule, the hot path, a deletion) gets its reasoning written into the change description or an ADR.

Checked in review: a change description names the assumptions it verified and the alternatives it rejected. "It compiled" is not verification.

ADR: `docs/adr/0008-think-before-every-step.md`.

## 3. No comments in source code

- Write no comments of any kind: line comments (`//`, `#`), block comments (`/* */`, `<# #>`), documentation comments (`///`, `/** */`), and XML comments (`<!-- -->`) are all banned, in code, build files, scripts, and configuration.
- Names, types, small functions, and tests carry the meaning. If code needs a comment to be understood, rename or restructure it.
- A non-obvious decision becomes an ADR in `docs/adr/`. The ADR names the code it governs; the code does not point back to it.
- A comment that excuses a hack is never allowed. Fix the hack, or delete the comment and file an issue that describes the hack.
- When porting code from another project, strip its comments. Turn its decision records into ADRs.
- Enforcement: `python3 scripts/comment_lint.py` ratchets against `.comment-baseline.json`. Counts may only go down. After you delete comments, run `python3 scripts/comment_lint.py --tighten` and commit the lower baseline. Never raise a baseline entry by hand. `--adopt` exists only for the first adoption of this rule on imported code, and requires an ADR.
- Exempt: `#!` shebang lines, and generated code under `bin/`, `obj/`, `target/`, and `node_modules/`.
- To repeat the cleanup, use the `/delete-comment` skill (`.claude/skills/delete-comment/SKILL.md`).

ADR: `docs/adr/0002-no-source-comments.md`.

## 4. Performance is measured and hill-climbed

The product must feel instant. Treat latency, bytes, and lag as tracked metrics, not impressions.

- The metrics, their definitions, and their budgets are in `docs/performance.md`. They are: step latency (split into observe, plan, act, and verify), end-to-end task latency, time to first action, bytes and tokens sent to the model per step, bytes over local IPC, process cold start, idle CPU, and resident memory.
- Every change to the observe → plan → act → verify path reports the affected metrics before and after, measured with the repository benchmark harness on the same machine.
- A regression needs an ADR that says why it is worth it. Without one, the change does not merge.
- Hill-climb: pick the worst metric against its budget, form a hypothesis, measure, keep the change only if the numbers improve, and repeat. Redesigning core infrastructure is allowed when the numbers prove it is faster overall.
- Only real measurements count. Never publish a number you did not measure.

ADR: `docs/adr/0004-performance-hill-climbing.md`.

## 5. Take what is good from open source, legally

- Ideas, designs, and protocols from any project are free to adopt. Record where they came from in `docs/research/`.
- Copy or port code only from projects licensed MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, or Zlib. Read the LICENSE file at the exact commit you copy from. Record the project, URL, commit, license, and the files you took in `THIRD-PARTY-NOTICES.md`.
- Never copy code from projects licensed GPL, LGPL, AGPL, SSPL, a non-commercial license, or no license at all.
- Model weights and datasets have their own licenses. Check each model or dataset card separately before shipping anything that depends on them.

ADR: `docs/adr/0005-learn-from-open-source.md`.

## 6. Product invariants

- Outcomes are exactly `committed`, `refused`, `failed`, and `indeterminate`. `committed` requires an `ExternalSideEffectObservation`. An OS or API success return is never proof.
- Model output is untrusted data. Validate every proposed action locally before running it. Actions that are destructive, external, financial, credential-related, or irreversible require user confirmation.
- Never type into or read password fields or payment-card fields (number, security code, expiry; ADR 0033). Never write commands, typed values, page text, screenshots, or credentials to diagnostics.
- Target platforms are Windows and macOS (`docs/adr/0006-target-windows-and-macos.md`).

## 7. Verification

- Run the verification commands in `README.md`, `python3 scripts/comment_lint.py`, and `python3 -m unittest discover -s scripts/tests` before calling work done. Report the actual output.
- If a check cannot run in your environment, say which check, and why.
- Do not commit generated code, build output, or secrets.

## 8. Innovate on every design, then let measurement decide

The conventional answer is where design starts, not where it ends. For every non-trivial design (a module, a protocol, an algorithm, a hot-path change):

1. **Name the conventional solution** that research (§1) turns up, and what it costs on the tracked metrics (§4): latency, bytes, tokens, model calls, `success_rate`.
2. **Generate at least two unconventional candidates**, each aiming to move one tracked metric by a large factor (2× or more), not by a few percent. Useful prompts:
   - Could this step disappear?
   - Could it run locally instead of remotely?
   - Could it overlap with another step?
   - Could it be learned once and reused?
   - Could the representation be fundamentally smaller?
   - What do the best papers and products do that nobody here has tried?
3. **Rank them by expected gain over cost and risk**, using evidence (papers, docs, measurements), not enthusiasm. Prototype the top candidate when it is cheap to try.
4. **Keep an innovation only if measurement shows it wins** on the target metric without lowering `success_rate` or weakening a product invariant (§6). An unmeasured innovation stays a proposal.
5. **Record the conventional option and the innovative options in the ADR.** Rejected ideas stay listed, with the reason, so they are not re-proposed blindly.

Innovation never overrides safety: validation, confirmation, password rules, and evidence-backed outcomes are fixed constraints, not trade-offs.

ADR: `docs/adr/0012-innovate-then-measure.md`.
