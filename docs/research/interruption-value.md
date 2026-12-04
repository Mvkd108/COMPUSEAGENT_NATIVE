# Pricing interruptions by learned value (idea 9)

Date: 2026-12-04. Decision record: `docs/adr/0037-interruption-value.md`.

## Question

Can the companion learn from the user's responses which interruptions are worth it, and hold back the rest, without missing the ones that matter?

## Sources

| Source | Status |
|---|---|
| E. Horvitz, "Principles of Mixed-Initiative User Interfaces", CHI 1999: expected-utility thresholds for acting versus not acting | **Not read.** All three copies tried on 2026-12-04 failed: microsoft.com timed out, dl.acm.org returned 403, erichorvitz.com returned 503. Not cited for any claim. |
| `crates/compuse-companion/src/attention.rs` (fixed rules: hourly budget, cooldown, quiet hours, reminder cap), this repository | Read |

The design below is our own. The claim that it matches the literature is **unverified** until the paper is read.

## What we adopt

- **Record each response** to an item as acted, snoozed or dismissed, keyed by (item kind, sender or app).
- **Probability of acting:** the Laplace estimate `(acted + 1) / (acted + ignored + 2)`. It starts at 0.5 with no history.
- **Value of an interruption:** `stakes(kind) × P(act)`.
  - Stakes are 1.0 for requests, commitments, deadlines and security; 0.9 for failures; 0.7 for questions.
- **An urgent item interrupts only if its value is at least `interrupt_cost`** (0.3 by default, `interrupt_cost_permille` 300). Otherwise it is queued: still listed, but not pushed.
- **Security alerts bypass the rule**, as they bypass the hourly budget today (tested with three dismissed alerts).
- **The existing rules still apply:** budget, cooldown, quiet hours and reminder cap.

## Rejected

- **A learned classifier over message text.** It would need training data that we lack, and it is opaque. Counts per sender are auditable.
- **Silently dropping low-value items.** Rejected: they are queued, never hidden.

## Open

- Persist the response counts across sessions. Today they live for one `Companion`.
- Decay old responses, so a sender can recover.
- Use the cost of breaking the user's focus (whether they are in another app) as a second term.
- Read the Horvitz paper and compare.
