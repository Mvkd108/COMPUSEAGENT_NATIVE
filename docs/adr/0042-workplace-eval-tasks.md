# 0042. Form, spreadsheet and two-window tasks; label neighbour in the selector

- Status: Accepted.
- Date: 2026-12-05.
- Governs:
  - `crates/compuse-eval/src/workplace.rs`: `CheckoutApp`, `SheetApp`, `MailApp` and their five tasks, and the oracle scripts for them in `oracle.rs`.
  - The neighbour term in `score_elements` (`crates/compuse-agent/src/select.rs`).
- Research: `docs/research/workplace-eval.md`.

## Context

The simulated suite had notes, settings, todo, sign-in and web tasks. OSWorld, the target benchmark (ADR 0031), has spreadsheets and multi-application workflows, and agents do worst on the workflows. The suite should fail where real agents fail before paid runs are spent.

## Decision

- **Five tasks are added**: `form_shipping`, `form_card_refused`, `sheet_set_march`, `sheet_big_update` and `mail_from_contacts`. Each has a state check, and four have an observable goal.
- **The selector adds a neighbour term.** An element directly after a matching element at the same depth scores 3 points per term that its predecessor matched.

## Measurement

| | calls | bytes per call |
| --- | --- | --- |
| Full | 1.21 | 1,887 |
| Selection without neighbour term | 1.26 | 1,979 |
| Selection with neighbour term | 1.21 | 1,770 |

- **Regression accepted.** Selection CPU rose from 29.2 to 30.7 µs at p50 (+1.5 µs). That is under 0.01% of the 40 ms observe budget, and it saves a model round trip on `sheet_big_update`, which is seconds.
- **Unchanged.** The suite stays at 100% success. Existing tasks send the same bytes with selection off. All existing selection assertions hold.

## Consequences

- The suite now has 19 tasks, 3 needing confirmation and 2 ending `refused`.
- The test that requires selection to halve bytes on crowded tasks allows 30% for the sheet. Every cell carries a value, so the kept 60 of 124 cells do not halve its bytes.

## Alternatives considered

- **Show-on-demand only** (status quo): correct but costs a call. Rejected on measurement.
- **Keep whole rows of any matched cell**: needs row structure that the simulated sheet does not expose, and real backends expose it inconsistently. Kept open: backends could name cells with their row header (research note, Open).
- **Raise `max_elements` for tables**: more bytes on every step to save a call on some. Rejected.
