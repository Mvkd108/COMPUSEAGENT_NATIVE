# Contracts between assistants (idea 8)

## Question

How can a requester's assistant send a request whose deliverable, due time and acceptance conditions arrive exactly, alongside the human message, so that the receiving companion does not have to guess them from prose and can catch a delivery that misses them before the requester does?

## Sources

1. **RFC 5546, iCalendar Transport-Independent Interoperability Protocol (iTIP)**, IETF, December 2009, <https://www.rfc-editor.org/rfc/rfc5546>. Read through a fetch agent.
   - Verbatim, section 1.4:
     - COUNTER is "Used by an Attendee to negotiate a change in an iCalendar object", for example to "change the due date for a task".
     - DECLINECOUNTER is "Used by the Organizer to decline the proposed counter proposal".
     - REPLY is "used in response to a request to convey Attendee status to the Organizer".
   - Verbatim, section 3: "iTIP messages are "text/calendar" MIME entities".
   - Summary only (unverified): the VTODO methods include REQUEST ("Assign a VTODO") and CANCEL.
2. **RFC 5545, iCalendar**, IETF, September 2009, <https://www.rfc-editor.org/rfc/rfc5545>.
   - Verified: the table of contents lists "Date-Time Due" (3.8.2.3).
   - Verified: the ABNF reserves `X-` names "for experimental use".
   - Unverified: the full VTODO property list and its STATUS values; those sections were not read.
3. **Agent2Agent (A2A) protocol specification**, version 1.0.0, <https://a2a-protocol.org/latest/specification/>. Read in part.
   - Defines `Task` with a lifecycle of states (submitted, working, completed, failed, canceled, rejected, input-required, auth-required) and `Artifact` outputs.
   - No due date and no acceptance criteria were found in the parts read. The last part of the page was not read.

## What we adopt

- **iTIP's negotiation verbs** for the methods: REQUEST, COUNTER, DECLINECOUNTER, REPLY with a participation status (ACCEPTED, DECLINED, COMPLETED), and CANCEL. A uid identifies the job across messages, as iCalendar's UID does.
- **One text line, not a MIME part.** Chat apps carry no `text/calendar` part, so the contract is a single `compuse-contract: {json}` line inside the human message. The human text stays readable, and the companion strips the line before running its prose detectors.
- **Due time as an RFC 3339 UTC timestamp.** iCalendar uses the same UTC form for DUE.
- **Acceptance conditions**, which neither iTIP nor A2A has: a file extension, a name fragment, or a link host. They are checked locally against what the user delivers, the way goals are checked against observations (ADR 0033).

## Safety

- A contract is untrusted data from another party.
  - It can only create or update the user's own to-do item; it never triggers an action.
  - It is accepted only from another person, never from the user's own messages.
  - It is limited to 2 KB, 8 acceptance rules and 200 characters per field.
  - Changes to an existing contract are accepted only from its original requester.
- Replies and counters are produced as text for the user to send. Nothing is sent automatically (AGENTS.md §6, external actions).

## Measured

Six paired jobs (`crates/compuse-companion/tests/contracts.rs`) send the same request as prose and as prose plus a contract. Three of the first deliveries miss the requester's conditions.

| | requests missed | wrong due time | bad deliveries not caught | extra client messages (model: 2 per error) |
| --- | --- | --- | --- | --- |
| Prose only | 1 | 2 of 5 | 3 | 12 |
| With contract | 0 | 0 | 0 | 0 |

The "2 messages per error" figure is a model of a clarification or revision exchange, not an observation of real threads. The corpus was written for this test, so the prose numbers show the gap, not a rate.

## Open

- Contracts need a sending side. The requester must also run compuse, or a connector must add the line. Idea 10 (output into existing places) is where outgoing lines get delivered.
- Mapping to and from a real iTIP `VTODO` over email (iMIP) is not built.
- Acceptance could later include content checks, such as video length, which need file inspection.
