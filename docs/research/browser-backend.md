# Browser backend over the Chrome DevTools Protocol

Researched 2026-12-03 for `crates/compuse-browser` (ADR 0016).

## Questions

1. How do we read a web page as an accessibility tree with stable element handles?
2. How do we act on elements and send keys without coordinates?
3. How do we keep the safety rules (no password access, allowlisted sites) on the web?

## Sources

| Ref | Source |
| --- | --- |
| [Protocol] | The protocol definition served by the browser itself, `GET /json/protocol`, from Chromium **158.0.8127.36**, protocol 1.3 (Playwright build 1243), read 2026-12-03. The public viewer at chromedevtools.github.io renders client-side and returned no content to a fetch, so the browser's own definition was used: it is authoritative for the exact version tested. |
| [Version] | `GET /json/version` from the same browser: `webSocketDebuggerUrl` and `Protocol-Version` 1.3. |
| [tungstenite] | `tungstenite` 0.30.0 source: the `client(request, stream)` handshake over any `Read + Write` stream, `send(Message::text)`, `read()`, and the `handshake` feature. |
| [browser-use] | browser-use docs, cited in `docs/research/open-source-computer-use.md`: Chrome 136+ blocks remote debugging of the default profile, so a separate `--user-data-dir` is used (unverified against Chrome's own notes). |

## Findings

- **[Protocol]** `Accessibility.getFullAXTree(depth?, frameId?) → nodes: AXNode[]`, marked experimental. `AXNode` has `nodeId`, `ignored`, `role`, `name`, `value`, `properties`, `parentId`, `childIds`, and `backendDOMNodeId`. `AXPropertyName` includes `focusable`, `focused`, `disabled`, `editable`, `readonly`, `checked`, `pressed`, `expanded`, and `selected`. **There is no password property.**
- **[Protocol]** Elements are acted on through:
  - `DOM.resolveNode(backendNodeId) → RemoteObject`;
  - `Runtime.callFunctionOn(functionDeclaration, objectId, arguments, returnByValue, userGesture, awaitPromise)`;
  - `DOM.focus(backendNodeId)` and `DOM.scrollIntoViewIfNeeded(backendNodeId)`;
  - `Input.dispatchKeyEvent(type keyDown|keyUp|rawKeyDown|char, modifiers, key, code, windowsVirtualKeyCode, text)`, where the modifiers bit field is "Alt=1, Ctrl=2, Meta/Command=4, Shift=8".
- **Measured on live pages** (this container, Chromium 158): about 5–10 ms p50 per observation for small pages, with the `examples/snapshot.rs` timing loop.
- **Found by inspecting live output, not documented:**
  - Inputs expose an inner editable "generic" node, sometimes behind an ignored node.
  - Password inputs expose a `StaticText` of bullets that reveals the password's length.
  - `<summary>` has role `DisclosureTriangle`.
  - `contenteditable` regions are role `generic` with `editable`.

## Adopted

- Handles are the `backendDOMNodeId`, compared only for equality. They go stale after navigation, and `resolveNode` failing maps to `StaleElement`.
- **Password detection:** `this.type === 'password'` is checked on each editable node through `callFunctionOn`. If the check itself fails, the node is treated as a password (fail closed). Password nodes keep only their role and ref. Writing to them is refused inside the page function, as well as by the engine.
- **Sealing:** every editable node's descendants are dropped, across ignored ancestors. This removes duplicate inner editors and the password-length leak.
- **Actions:**
  - Clicks, toggles, selects, and expands run as `scrollIntoView` followed by `this.click()`, with `userGesture`.
  - Values are set through the native value setter, followed by `input` and `change` events, so framework-controlled inputs update.
  - Keys go through `Input.dispatchKeyEvent`, with `text` only for printable keys without command modifiers.
- **The application id is `web:<host>`**, so `--app` allowlists websites exactly as it allowlists desktop apps. Navigation is not a model action. The user chooses the starting URL with `--url`.
- The endpoint must be `ws://` (local). The user runs a separate Chrome profile with remote debugging.

## Open

- Navigation as an agent action, with an origin allowlist: needed for the "streaming service" scenario.
- Cross-origin iframes. `getFullAXTree` takes `frameId`; out-of-process iframes need target attachment.
- Shadow DOM and canvas apps. Vision fallback, per UFO2, is planned.

## Live test startup on concurrent runners

Question: how can the live fixture know that the DevTools endpoint belongs to the Chrome it just started and already serves its test page? Chromium's [remote debugging server](https://chromium.googlesource.com/chromium/src/+/0075e8c8afaf5b404cc0a9cc28312ec34178cc63/chrome/browser/devtools/remote_debugging_server.cc) selects an ephemeral port for `--remote-debugging-port=0`; its [DevTools HTTP handler](https://chromium.googlesource.com/chromium/src/+/0075e8c8afaf5b404cc0a9cc28312ec34178cc63/content/browser/devtools/devtools_http_handler.cc) publishes the selected port in the test profile's `DevToolsActivePort`. Google's [Changes to remote debugging switches to improve security](https://developer.chrome.com/blog/remote-debugging-port) (2025) confirms that Chrome 136 and later require a non-default profile.

The former launcher dropped its temporary TCP listener before Chrome could bind the selected port. A TCP readiness probe could succeed without demonstrating that this Chrome was ready. On the failing Ubuntu job, connection was refused at the DevTools discovery call, before the fixture navigated anywhere. The launch-and-connect interval was about 313 ms, not the 20-second launch timeout. The logs do not distinguish a port collision from an early Chrome shutdown; neither is confirmed. The existing test passed on a subsequent Ubuntu run without changes. Let Chrome own port selection, poll discovery and attachment, and report early child exit instead of continuing after a blind wait.
