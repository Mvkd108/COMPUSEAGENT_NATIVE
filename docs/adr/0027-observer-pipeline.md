# 0027. Observer pipeline: consent, diff and debounce before the companion

- Status: Accepted
- Date: 2026-12-03
- Governs: the `compuse-observer` crate (`Observer`, `Consent`, `TextFrame`, `Line`, `CaptureStats`, `Debouncer`).

Research: `docs/research/screen-observer.md`.

## Context

Platform sources (UI Automation on Windows, AX on macOS) will re-read a changed subtree and hand over its text. Everything after that is the same on both platforms and must be correct before any live source exists:
- consent;
- password exclusion;
- turning repeated re-reads into new messages only;
- redaction;
- turning event storms into a few reads.

## Options (§8)

- **Conventional: store every re-read (Recall and screenpipe store snapshots and search them).** Bytes grow with screen time, and every re-read is new data to scan.
- **Adopted: diff before anything is stored.** Each frame is diffed per app and conversation by `TranscriptDiff` (ADR 0022). Only new lines become `Observation`s, and they are redacted on creation. Bytes grow with new text, not with screen time.
- **Debounce in the platform thread.** Each event only marks its subtree dirty. A subtree is re-read once it has been quiet for `quiet_ms`, and at the latest `max_wait_ms` after its first change, so a constantly busy chat is still read. Rejected alternative: read on every event, which is what the event storms of a busy chat would make expensive.

## Decision

- **Consent is checked first**, before any line is looked at. A frame is refused if:
  - observation is paused;
  - the app is not on the allowlist (matched case-insensitively);
  - the window is excluded from capture (`WDA_EXCLUDEFROMCAPTURE` on Windows, to be filled in by the source);
  - the window title marks private browsing ("InPrivate", "Incognito", "Private Browsing", "Private Window").
- **Password lines are dropped**, and counted, never stored (`AGENTS.md` §6). The source marks them from the accessibility tree (`IsPassword`, `AXSecureTextField`).
- **Authorship.** The diff key includes the author, so the same words from two people are two messages. A line marked `from_user` becomes `Author::User`. A named author becomes `Author::Other`. Otherwise the author is `Unknown`. How chat apps expose authors is still open (research), so the source decides; nothing is guessed here.
- **Limits.** Lines are cut at 2000 characters.
- **Stats** count frames, refused frames, bytes seen, bytes emitted and dropped password lines. They hold no text, so they are safe for diagnostics.

## Measurements

In the test where a conversation is re-read three times as it grows and scrolls, emitted bytes are under half of bytes seen. That is a synthetic check, not a field measurement. Real ratios need live sources.

## Consequences

- A live source only has to produce `TextFrame`s, one per re-read conversation.
- The private-window title check is a heuristic. Browsers' exact titles must be verified live.
