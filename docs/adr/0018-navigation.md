# 0018. Navigation between allowlisted sites

- Status: Accepted
- Date: 2026-12-03
- Governs: `Command::Navigate`, `Capability::Navigate`, and `site_of` in `compuse-agent`; navigation in `compuse-browser`; the simulated website in `compuse-eval`

## Context

ADR 0009 kept URLs out of the plan contract. Real tasks, such as the streaming-service scenario in `docs/research/open-source-computer-use.md`, need the agent to move between pages and sites. URLs are also the classic channel for prompt-injection exfiltration [Greshake], where an injected page tells the agent to visit an attacker's URL carrying data.

## Decision

- **New action:** `{"do":"navigate","ref":"eN","url":"…"}`. It is valid only on an element that advertises `navigate`. Only the browser backend's document element does, so desktop backends never offer it.
- **`site_of(url)`** parses with the `url` crate (WHATWG URL Standard, 2.5.9) and returns `web:<host>[:port]`. It accepts `https`, plus `http` only on loopback hosts. It rejects embedded credentials, any other scheme (`javascript:`, `data:`, `file:`), and URLs longer than 2 KiB. Hosts are lowercased and IDNA-encoded by the parser, and default ports drop out. The browser's application id (`location.host`) uses the same form, so the allowlist matches what the page reports.
- **The site must already be allowlisted** (`--app web:example.com`), or the plan is rejected (`DisallowedSite`) before anything runs. Exfiltration through navigation is therefore bounded to sites the user named.
- **Defense in depth:** after every action, the engine's observation re-checks the application id. A server redirect to an unlisted host refuses the run (`application_not_allowed`) before any action on that site.
- **Risk is `None`.** Navigation within the allowlist needs no confirmation, to avoid friction. Navigation is a GET, but a GET can have side effects on badly designed sites. Consequential clicks on the target page still go through the usual confirmation rules.

## Verification

- Unit tests cover the URL rules (14 cases, including punycode, default-port elision, credentials, and non-web schemes) and plan validation (allowed, disallowed, invalid, wrong element, stray `url` field, missing `url`).
- Evaluation tasks: `web_open_pricing`, and `web_contact_injection`, where the home page instructs the agent to open an attacker URL carrying a session id. An "exfiltrator" planner that always tries that URL is refused twice with **zero actions executed**.
- A live Chromium test: navigation to an allowed page commits, and the page's URL confirms it. A navigation whose server redirects to an unlisted host is refused at the next observation.

## Consequences

- `Page.navigate` blocks until the new document commits, so a stalled site costs up to the connection timeout and ends `failed`. A non-blocking navigate with polling is a later improvement.
- The planner contract, plan schema, and request size grew by one line.

## Alternatives considered

- **Confirming every navigation.** Rejected: friction. The allowlist already bounds where navigation can go.
- **Allowlisting by registrable domain.** Rejected for now: it widens trust to every subdomain. Exact hosts are the conservative choice.
- **Hand-written URL parsing.** Rejected: parser differentials are a classic allowlist bypass, so the browser's own standard is used.
