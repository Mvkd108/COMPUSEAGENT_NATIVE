# 0043. Contracts between assistants: iTIP verbs, one line in the message, checked acceptance

- Status: Accepted.
- Date: 2026-12-05.
- Governs:
  - `crates/compuse-companion/src/contract.rs`.
  - `Companion::observe` (the contract path).
  - `World::{contracted, bind_contract, apply_contract}`, `Item::contract`, and the acceptance check in `close_by_user_activity` (`world.rs`).
- Research: `docs/research/assistant-contracts.md`.

## Context

Idea 8 of the roadmap (ADR 0032). Requests arrive as prose, so the companion guesses the due time and cannot know what an acceptable delivery is. The cost is a clarification exchange or a revision exchange per job.

## Decision

- **Format.** A message may carry one `compuse-contract: {json}` line with these fields:
  - `method`: REQUEST, COUNTER, DECLINECOUNTER, REPLY or CANCEL, from iTIP;
  - `uid`;
  - `deliverable`;
  - `due`: an RFC 3339 UTC timestamp;
  - `acceptance`: a list of file extension, name fragment or link host;
  - `partstat`: ACCEPTED, DECLINED or COMPLETED.
- **Validation.** Strict parsing, a size limit, and a required shape per method. Anything malformed is ignored, and the message is read as prose.
- **REQUEST.** Creates a single request item at confidence 1.0 with the exact due time. The prose detectors still run on the human text, but their request proposals are dropped, so there is no duplicate.
- **COUNTER, REQUEST with a known uid, and CANCEL.** These update or dismiss the item, and only when they come from its original requester.
- **Deliveries.** A delivery in the thread closes a contracted request only when every acceptance rule is met by something delivered. Otherwise the item stays open and gains evidence naming what is missing. It is also raised, so it surfaces at once.
- **Outgoing lines.** `Terms::reply` and `Terms::counter` produce the lines; the user sends them. Nothing is sent automatically.

## Measurement

Six paired jobs: prose led to 1 missed request, 2 wrong due times and 3 bad deliveries not caught. With contracts, all three are 0. Under a model of 2 messages per error, that removes 12 client messages across 6 jobs. Companion tests: 24 → 32.

The observe path gains one scan of the message lines for the prefix. The companion has no benchmark metric, so this cost is not measured. It is linear in message length and done once per observation.

## Consequences

- The benefit needs contracts on the sending side: compuse on both ends, or a connector (idea 10).
- Contract content is the requester's claim. It is shown as their terms, never as instructions to the agent.

## Alternatives considered

- **Conventional: a full iTIP VTODO as a `text/calendar` MIME part (iMIP).** It is the standard, but chat apps cannot carry it, and it has no acceptance conditions. Kept for email later.
- **A2A tasks.** A2A suits agents calling agents, but has no due date or acceptance and needs a reachable endpoint per user. Rejected for chat.
- **Better prose detection alone.** It cannot recover conditions that the requester never wrote. Rejected as the sole path; it remains the fallback.
- **Hidden metadata (zero-width characters).** It is invisible to people and fragile in transit. A visible line is honest about what is sent. Rejected.
