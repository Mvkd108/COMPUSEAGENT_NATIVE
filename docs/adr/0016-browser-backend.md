# 0016. Browser backend over the Chrome DevTools Protocol

- Status: Accepted
- Date: 2026-12-03
- Governs: `crates/compuse-browser`; `--backend browser` in `compuse`
- Research: `docs/research/browser-backend.md`

## Decision

- `BrowserBackend` connects to a local Chrome DevTools endpoint, attaches to the first page target over a synchronous WebSocket (`tungstenite` 0.30, no TLS), and enables the DOM, Accessibility, Page, and Runtime domains.
- **Observation:** `Accessibility.getFullAXTree`, in document order. Ignored nodes are skipped and their children kept. Names that duplicate the parent's static text are dropped, and editable subtrees are sealed. Each node maps to the engine's `RawElement`, with roles and capabilities derived from AX roles and properties.
- **Actions:** page functions run through `Runtime.callFunctionOn`, and keys through `Input.dispatchKeyEvent`.
- **Password safety:** passwords are detected per editable node, failing closed. They never expose a name, value, or length, and are never written.
- **Identity:** the application id is `web:<host>`, allowlisted with `--app`.

## Verification

Three live tests launch Chromium 158 headless (`--ignored` locally, and run on CI's Ubuntu job with `COMPUSE_CHROME`):

1. The observation shows roles, names, and states, and hides password contents, length, and inner editors.
2. **The full engine completes a three-action task in a real page, and the DOM confirms the result**: the search value, the results text, and the checkbox state.
3. The backend refuses to write a password field, and key events type text.

Five unit tests cover parsing, ordering, sealing across ignored ancestors, role and capability mapping, and the key-event modifier bits.

## Innovation (§8)

- **Conventional:** screenshot-based browser agents, or CSS selectors.
- **Adopted:** the browser's own accessibility tree, the same representation as on the desktop. One engine, one contract, and one safety model span desktop apps and websites.
- **Measured:** about 5–10 ms per observation on small pages.
