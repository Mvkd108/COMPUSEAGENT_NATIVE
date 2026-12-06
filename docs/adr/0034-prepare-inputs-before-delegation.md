# 0034. Prepare inputs with the user's browser before delegating

- Status: Accepted
- Date: 2026-12-06
- Governs:
  - `compuse-browser`: `BrowserBackend::download` and `DownloadError`;
  - `compuse-delegate`: `Fetcher`, `prepare`, `links_to_fetch` and `PrepareError`;
  - `compuse-cli`: `compuse delegate --fetch-with`.
- Amends ADR 0024.

## Context

Hardest-task fix 8. A client sends a Drive link. Headless Claude Code can't sign in to Drive, but the user's own browser already is. Nothing chained *download into the job folder* ahead of *delegate*.

## Research

- **Chrome DevTools Protocol, `browser_protocol.json`** (ChromeDevTools/devtools-protocol, master, read 2026-12-06):
  - `Browser.setDownloadBehavior` (experimental) takes `behavior` (`deny`, `allow`, `allowAndName` or `default`) and a `downloadPath`, which is required for `allow`.
  - `Page.setDownloadBehavior` is deprecated.
- **Verified live in this repository.** The command is accepted on a page-target session. A navigation to an `attachment` response saves the file under its suggested name, with a `.crdownload` file while in progress (`downloads_land_in_the_job_folder_and_the_default_is_restored`).

## Options (§8)

| Option | Cost | Verdict |
|---|---|---|
| Conventional: tell the delegated agent to fetch the link itself | It has no browser session, so a private Drive file fails. It also spends model calls. | Rejected |
| Our computer-use agent clicks "Download" on the page | A planner call per step. Works for pages that need a click. | Kept for later, behind the same `Fetcher` trait |
| **Direct download in the user's signed-in browser through CDP, into the job folder, then restore the default** | No model call, a single navigation | **Adopted** |
| Copy the user's cookies into an HTTP client | Moves credentials out of the browser | Rejected (§6: credential handling) |

## Decision

- `prepare` takes a brief and a `Fetcher`.
  - Each https link (or http on loopback, per `site_of`) is fetched into the job folder.
  - The fetched file must land directly in that folder.
  - The link is then replaced by the local file name, so the delegated agent sees `- shoot-raw.mp4` and never sees the URL.
- Any fetch failure stops the chain before the agent starts (`PrepareError`). Links that aren't https stay as links.
- The download behaviour is set for the fetch and restored to `default` afterwards, whether the fetch succeeded or not.
- The CLI lists the sites, not the full URLs, and asks before downloading. The user's cookies for those sites are used, and a link from someone else's message is untrusted. The user has to agree to that for each job.

## Measurements

No model calls are added. The download time is the transfer time plus up to 200 ms of polling.

End to end in this container (local server, headless Chromium, the fake agent): `compuse delegate --fetch-with` downloaded a 50 kB file into the job folder, the prompt listed it as a local input, and the agent drafted.

## Open

- Pages that need a click before the download starts, such as the Drive viewer, need the computer-use `Fetcher`. Not built.
- Live test with a real signed-in Drive: not run.
