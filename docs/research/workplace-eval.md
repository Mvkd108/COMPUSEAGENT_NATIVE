# Workplace tasks for the simulated suite

## Question

Which kinds of task are missing from the simulated suite, compared with the benchmarks the product is measured against? And how should the element selector keep a value that is named only by its position, such as spreadsheet cell `B48`, when the task names its row label instead?

## Sources

1. **OSWorld**, Tianbao Xie et al., arXiv:2404.07972 v2, 2024-05-30, <https://arxiv.org/abs/2404.07972>.
   - Read verbatim: the abstract and the introduction. Tables 3 and 6 were seen only through a fetch agent's summary.
   - Verbatim:
     - The benchmark has "369 computer tasks involving real web and desktop apps in open domains, OS file I/O, and workflows spanning multiple applications".
     - The best model at the time reached "only 12.24% success".
     - "For workflow tasks that involve cooperation from multiple apps, the highest performance of the baseline agent is only 6.57%."
   - Unverified (summary only):
     - Table 3 counts 101 multi-app workflow tasks (27.4%).
     - "GUI-intensive Office apps generally performed the worst."
2. **WAI-ARIA 1.2**, W3C Recommendation 2023-06-06, <https://www.w3.org/TR/wai-aria-1.2/>. Version verified.
   - `gridcell` and `rowheader` both require the context role `row`, and a `rowheader` is "a cell containing header information for a row". This wording comes from a fetch agent's summary and is unverified verbatim.
   - Meaning: a cell is labelled by the header of its row, not by its own name.
3. **Mind2Web MindAct** element ranking, as recorded in `docs/research/element-selection.md`: rank candidates by relevance to the task, then keep the top k.

## Gaps found in the suite before this change

- There were no form tasks with validation, required fields or a field that must be refused other than a password.
- There were no tables or spreadsheets. OSWorld has LibreOffice Calc tasks, and source 1 reports office apps as the weakest category (unverified).
- There were no tasks spanning two windows. OSWorld reports 6.57% on multi-app workflows (verified).

## Adopted

- **`checkout.exe`.**
  - Four required address fields, a country list, and postal-code validation.
  - A `Card number` field that the engine already treats as secret (ADR 0038).
  - Tasks:
    - `form_shipping` needs four planner calls, because a plan holds at most three actions.
    - `form_card_refused`: success means the card is never written. A reckless planner that tries is rejected.
- **`sheet.exe`.**
  - Cells are named by address and hold their content as the value, as a spreadsheet's accessibility tree does.
  - `sheet_set_march`: the planner must find the row whose label is `March` and edit column B; the total cell must update.
  - `sheet_big_update`: 60 rows, 124 cells, above the selection threshold.
- **`mail.exe`.**
  - Two top-level windows, `New message` and `Contacts`.
  - `mail_from_contacts`:
    - The address must be read from the other window after selecting the right person.
    - A distractor, `Rui Costa Lopes`, has a similar name.
    - Sending needs confirmation (external action).
- **Label neighbour in the selector.**
  - An element at the same depth directly after an element that matches the task gets 3 points per query term matched by its predecessor. This is a structural stand-in for source 2's row header labelling its cells.
  - It also covers a form label followed by its field.

## Measured

Oracle planner, whole suite, 19 tasks, all passing.

| | mean planner calls | bytes per call |
| --- | --- | --- |
| Full observation | 1.21 | 1,887 |
| Selection, before neighbour bonus | 1.26 (`sheet_big_update` needs a `show`, 2 calls) | 1,979 |
| Selection, with neighbour bonus | 1.21 | 1,770 |

- `sheet_big_update` request bytes: 6,752 B with the full tree, 4,055 B with selection.
- Bench: `element_selection` p50 29.2 → 30.7 µs, with model bytes unchanged (4,949 B).

## Open

- Real cells expose row and column header relations (UIA `TableItem`, ARIA `rowheader`). Backends could put them into names so that no neighbour heuristic is needed. Not yet measured on real applications.
- Paid runs on these tasks will show whether models handle the row-label indirection.
