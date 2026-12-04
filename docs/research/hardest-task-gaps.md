# Closing the hardest-task gaps

Date: 2026-12-04.

## Question

What would it take to make the companion handle one client job across a week (`docs/product/hardest-task.md`) without wrong closures, lost revisions, duplicate follow-ups, late bills, or a payment card being typed by the agent?

## Sources

1. WHATWG, *HTML Living Standard*, §4.10.18.7 "Autofill", fetched 2026-12-04: https://html.spec.whatwg.org/multipage/form-control-infrastructure.html. It defines the autofill field names `cc-number` ("Code identifying the payment instrument (e.g. the credit card number)"), `cc-exp`, `cc-exp-month`, `cc-exp-year`, `cc-csc` ("Security code for the payment instrument …") and `cc-type`, together with name fields such as `cc-name`.
2. `docs/research/commitments.md` (this repository): the earlier source review for requests and commitments. Its cue lists are reused.
3. `crates/compuse-companion/days/client-week.json`: the scripted week, previously in `days-open/`, which is the regression target.

## What each source says, and what we adopt

- **Payment fields.** The HTML standard names a fixed set of card fields. We adopt `cc-number`, `cc-csc`, `cc-exp`, `cc-exp-month`, `cc-exp-year` and `cc-type` as automation identifiers. We also match visible labels: "card number", "CVC", "CVV", "security code", "expiry", "expiration", "MM/YY" and similar. The cardholder name (`cc-name`) is not treated as secret: it is printed on the card but is not a credential.
- **Closure.** The source review in `commitments.md` treats a sent artifact as evidence of delivery. We keep that for commitments. A request now closes on a sent file only if the user's message does not mark it as partial ("first cut", "draft", "for now", "only", "v1", "preview" and similar).
- **Jobs, follow-ups, undated requests, bill lead time and commitment wording** come from the walkthrough itself. They are product rules, not findings from a source. They are tested on scripted days, not on real traffic.

## Measurements

The companion was run as `compuse companion day <day>`, comparing the same machine before and after the change:

| Day | Before | After |
|---|---|---|
| client-week | 6/6 found, 6/8 useful, closures 2/3, 4 expectations missed | 6/6 found, 11/11 useful, closures 3/3, 0 missed |
| The other 7 days | — | Identical numbers |

The agent was measured with `compuse-bench`, with the before and after binaries run interleaved twice:

| Metric | Before | After |
|---|---|---|
| `snapshot_build` p50 | 32.9–33.2 µs | 37.0 µs |
| `engine_run_two_steps…` p50 | 196–201 µs | 214 µs |

A first version of the card check allocated two `String`s per element and cost 137 µs. It was rewritten without allocation.

## Open

- **Browser card fields.** The browser backend does not yet copy the `autocomplete` attribute into `automation_id`, so browser card fields are recognised by label only. This is unverified against real checkout pages.
- **Partial and acceptance cue lists.** These are hand-written. A false "partial" leaves a request open, which is the safe direction. A missed "partial" closes a request early.
- **Prepare steps.** They are listed and checked for presence in the job folder, but not executed automatically. Running the browser agent from `compuse delegate` needs a live browser test.
