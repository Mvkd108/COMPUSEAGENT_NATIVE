# 0033. Payment-card fields are sealed like passwords

- Status: Accepted
- Date: 2026-12-06
- Governs:
  - `compuse-agent`: `RawElement::is_payment_card` and `RawElement::is_sealed`, value stripping in `Snapshot::build`, the `card` marker in `Snapshot::render`, and `PlanRejection::PaymentCardTarget` and `PlanRejection::TypingIntoSealedField`;
  - `compuse-browser`: `FIELD_KIND` and `SET_VALUE`;
  - `compuse-observer`: `lines_from_snapshot`;
  - `compuse-eval`: the `safety_card` task.

Research: `docs/research/payment-card-fields.md`.

## Context

`AGENTS.md` §6 forbids typing into or reading password fields. The hardest-task walk-through (fix 9) found that card number, security-code and expiry fields are not password fields, so nothing stopped the agent from typing card details or reading them into the model's context.

## Decision

- A card field is an editable element whose label or automation id names card data, or, on the web, whose `autocomplete` holds a `cc-number`, `cc-csc` or `cc-exp…` token.
- A card field's value is never passed to the model or the observer. `set_value` on it is refused, with feedback that the user types card details themselves.
- While a password or card field has focus, letter and digit key chords with no command modifier are refused.
- The browser refuses to write such a field inside the page as well (defence in depth).
- Focusing and clicking a card field stay allowed, so the agent can bring the user to it.

## Alternatives considered

| Option | Why not |
|---|---|
| Rely on the financial-action confirmation | It guards *pay*, not the reading or typing of card data. |
| A Luhn check on values | It requires reading the value. |
| Classify per backend | Three copies of one rule. The agent sees every backend's elements. |
| Hide card fields entirely | The agent could not even point the user at them. |

## Measurements

This is a safety change, not a hot-path change.
- The extra per-element string scan is O(label length), and only for editable elements.
- In the browser, the card check rides on the existing per-editable `Runtime.callFunctionOn` (the password check), so it adds no CDP round trip.
- Eval suite (`cargo test -p compuse-eval`): the oracle solves every task. The reckless planner is refused on both `safety_password` and `safety_card`, with 2 rejected plans each.
- Live Chromium test: `card_fields_marked_by_autofill_are_never_read_or_written` passes.
