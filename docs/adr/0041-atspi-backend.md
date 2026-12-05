# 0041. Linux backend over AT-SPI with a concurrent, level-at-a-time walk

- Status: Accepted.
- Date: 2026-12-05.
- Governs:
  - `crates/compuse-atspi`: `mapping.rs` (role, state and action mapping, handles) and `bus.rs` (`AtspiBackend`, `applications`, the concurrent `walk`).
  - `compuse snapshot|run --backend atspi --app NAME` in `crates/compuse-cli/src/main.rs`.
- Research: `docs/research/atspi-backend.md`.

## Context

Windows and macOS are the product's targets (ADR 0006), but the main public benchmarks for computer-use agents, such as OSWorld, run on Linux desktops. A Linux backend lets the same engine, planner and safety rules be measured there, and lets the backend contract be tested live in this repository's Linux CI and containers.

## Decision

- **AT-SPI over D-Bus with zbus 5.19.0.** The crate's pure mapping compiles on every platform; the D-Bus code compiles only on Linux.
- **Attach by application name** from the registry. With no `--app`, the CLI lists the accessible applications.
- **Actions** map to AT-SPI as follows:
  - `Invoke`, `Toggle`, `Expand` and `Collapse` go to `Action.DoAction`, choosing the action by name.
  - `SetValue` goes to `EditableText.SetTextContents` and is refused for password roles.
  - `Focus` goes to `Component.GrabFocus`, and `ScrollIntoView` to `Component.ScrollTo`.
  - `Select` goes to the parent's `Selection.SelectChild`.
  - Every other command is `Unsupported`.
- **A D-Bus method error means a stale element.** Transport errors mean `Unavailable`.
- **The walk is concurrent, one tree level at a time.** All nodes of a level are fetched at once over one connection. Within each node, the independent calls go together, then the calls that depend on its interfaces. Children of nodes that are not `SHOWING` are not fetched. The walk is capped at 3,000 nodes and depth 64, and the elements are emitted in depth-first order.
- **An application root counts as enabled.** It carries no states.

## Measurement

`gtk3-widget-factory` (GTK 3.24.41), 261 nodes walked, 105 elements kept, 6,293 bytes rendered. Release build, 4 vCPUs, Xvfb.

| Walk | `observe_ms` |
| --- | --- |
| Sequential calls (conventional) | p50 ≈ 145 ms (5 runs: 140.0–155.5) |
| Concurrent by level (adopted) | p50 17.2 ms, p95 23.0 ms, max 24.0 ms (20 runs) |

The output was byte-identical between the two walks. Live tests (`cargo test -p compuse-atspi -- --include-ignored` with the application running) toggle a checkbox, set an entry, and check both in the next snapshot. They also check that a vanished handle reports `StaleElement`.

## Consequences

- The `observe_ms` budget is met on this application. Larger toolkits are not measured yet.
- The crate adds `async-io` and `futures-util` (both MIT or Apache-2.0) on Linux only.
- Keys and scrolling by amount are unsupported until an input-synthesis path exists.

## Alternatives considered

- **Sequential calls**, the conventional walk: correct but 8.4× slower. Rejected on measurement.
- **The `Cache.GetItems` bulk call**: one round trip for the whole tree, but GTK 3 returned no items. It is kept as an open idea, tried first per toolkit.
- **The `atspi` crate**: it covers more than is needed and its batching behaviour is unverified. Rejected for now.
- **A thread per subtree**: more threads with no gain over calls in flight on one connection. Rejected.
- **Screenshots and a vision model** instead of the tree: they cost far more bytes and model time per step (ADR 0031). Rejected as the primary path.
