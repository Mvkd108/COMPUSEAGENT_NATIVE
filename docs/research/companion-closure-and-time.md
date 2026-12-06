# Companion: due times, delivery closure, linked jobs and follow-ups

Date: 2026-12-06.

## Question

The hardest-task walk-through (`docs/product/hardest-task.md`) found seven companion defects. The research had to answer two questions:

1. How should a rule-based parser read a time that follows a day ("Friday 3pm", "tomorrow noon") without reading every number as a time?
2. When does a file the user sends *fulfil* a request, rather than merely make progress on it?

## Sources

- **[Duckling]** Facebook. *Duckling*, `Duckling/Time/EN/Rules.hs`, main branch, fetched 2026-12-06. https://github.com/facebook/duckling. BSD-3-Clause (LICENSE read). Only the ideas below were used; no code was copied.
  - `ruleTODLatent` reads a bare integer from 0 to 23 as a *latent* time of day.
  - A latent time stops being latent in three ways:
    - after "at" or "@" (`ruleAtTOD`);
    - with an am/pm suffix (`ruleTODAMPM`) or "o'clock";
    - when it is intersected with a non-latent time such as a weekday (`ruleIntersect`: the result is `notLatent` when either side is non-latent).
  - "noon", "midnight" and "EOD" are times on their own (`ruleNoonMidnightEOD`).
- **[Cohen04]** Cohen, Carvalho and Mitchell, EMNLP 2004 (already read; see `commitments.md`). Their verbs separate *Deliver* from *Commit* and *Request*: a delivery fulfils a commitment. Nothing in the paper says a partial delivery fulfils a request.

## What we adopt

- **The latent-hour rule [Duckling].** A number becomes a time only in these cases:
  - it follows a cue word (by, before, at, until, till);
  - it carries am/pm, or is "noon" or "midday";
  - it sits next to a day word (a weekday, today, tonight, tomorrow).

  So "Friday 3pm" and "tomorrow noon" now parse, while "60 seconds", "at 0:32" and "add 2 more slides" do not.
- **A delivery fulfils commitments; it fulfils requests only when it is not marked partial [Cohen04].**
  - A delivery is marked partial by words such as "first", "draft", "rough", "v1", "wip", "for now" and "so far". These can appear in the message, in the file name, or in the commitment the delivery closes.
  - A partial delivery counts as progress on the request.
  - The cue list is ours and is unverified against any corpus.
- **Follow-ups** ("any chance you…", "any update", "following up", "just checking" and similar) from the same person in the same thread raise the open item instead of creating one. The list is ours and unverified.
- **Linked jobs.**
  - A new request from the same person in the same thread links to the latest request there, provided that request is open or closed within a week, and arrives an hour or more after it.
  - Inside that hour, messages still merge into one item, as before.
  - A linked request inherits the job's due time when it states none.

## Rejected

- **Parse every bare number as an hour (the previous behaviour, minus the cue).** This would read "60 seconds" and "2 more slides" as times.
- **Close a request only when the user confirms.** This is safe, but it would make the user confirm every delivery. A file with no partial marker closing the request is the common case (`days/video-week.json`).
- **A model to judge whether a delivery is complete.** This may well be better, but it is a model call on every send, and there is no labelled data to measure it with. Deferred to the learned layer (layer 5).

## Open

- The partial and follow-up cue lists are English only, and come from the author rather than from data.
- A request that lists parts ("English and Spanish captions") could be checked part by part against the delivery message. Not done.
