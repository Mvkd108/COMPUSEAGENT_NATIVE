# AT-SPI backend for Linux

## Question

How can the agent observe and act on Linux desktop applications through the accessibility tree, within the `observe_ms` budget (p50 ≤ 40 ms), so that Linux benchmarks such as OSWorld can be run against the same engine?

## Sources

1. **AT-SPI 2 GObject introspection data**: `/usr/share/gir-1.0/Atspi-2.0.gir`, from the Ubuntu package `libatspi2.0-dev` 2.52.0-1build1, owned by the GNOME project. Read for the numeric values of `AtspiRole`, `AtspiStateType`, `AtspiCoordType` and `AtspiScrollType`, and for the method names of the `org.a11y.atspi.*` interfaces.
2. **Live D-Bus introspection** of `gtk3-widget-factory` (GTK 3.24.41, Ubuntu package `libgtk-3-0t64` 3.24.41-4ubuntu1.3) under `at-spi2-core` 2.52.0 on Xvfb, read with `gdbus` and with this crate. Observed:
   - The session bus service `org.a11y.Bus` at `/org/a11y/bus` answers `GetAddress` with the address of the separate accessibility bus.
   - The registry `org.a11y.atspi.Registry` at `/org/a11y/atspi/accessible/root` lists one child per application.
   - The application root has role `APPLICATION` and an empty state set. Its child is the frame.
   - GTK 3's `org.a11y.atspi.Cache` at `/org/a11y/atspi/cache` returned no items, so the tree must be walked node by node.
3. **D-Bus Specification**, version 0.43 (revision 2024-10-29), freedesktop.org, <https://dbus.freedesktop.org/doc/dbus-specification.html>. A reply carries a `REPLY_SERIAL` header field "indicating the serial number of the `METHOD_CALL` being replied to". The specification says nothing explicit about several calls being outstanding at once, and gives no general ordering guarantee. This section was read through a fetch agent: the method-call and header-field sections were quoted verbatim, the tail of the page only as a summary.
4. **zbus 5.19.0**, Zeeshan Ali Khan and contributors, MIT, crate source in the local cargo registry. `Connection::call_method` is an `async fn` on a shared connection, and the blocking `Connection::inner()` exposes the async connection. `zbus::block_on` exists but is `#[doc(hidden)]`, so it is not used.
5. **async-io 2.6.0** (`block_on`), Apache-2.0 OR MIT, and **futures-util 0.3.34** (`join_all`, `join4`), MIT OR Apache-2.0. License fields were read from each crate's `Cargo.toml` at those versions.
6. **atspi crate 0.30** (Apache-2.0 OR MIT): considered in place of hand-written calls. It is async-first and pulls a larger dependency graph. This crate needs a handful of methods. Unverified: whether it batches or pipelines calls internally. Not read beyond its license and description.

## What we learned and adopted

- **Bus discovery.** Connect to the session bus, ask `org.a11y.Bus.GetAddress`, then connect to that address. Applications are children of the registry root, matched by `Name`.
- **One round trip per property is the cost.** A node needs `GetRole`, `GetState`, `GetInterfaces`, `Properties.GetAll(Accessible)`, and then, depending on its interfaces, `GetActions`, `GetText`, `GetExtents` and `GetChildren`. Sent one at a time, 261 nodes took a p50 of about 145 ms (5 runs, release build, 4 vCPUs), over the 40 ms budget.
- **Calls may be in flight together.** Each reply names the serial of its call (source 3), and zbus matches replies by serial on one connection (source 4). The walk therefore fetches one tree level at a time: every node of the level is asked concurrently, and within a node the four independent calls go together, then the four dependent ones. Output is byte-identical to the sequential walk. Measured p50 17.2 ms, p95 23.0 ms, max 24.0 ms over 20 runs: 8.4× faster at p50.
- **Password text is never read.** Nodes with role `PASSWORD_TEXT` have no name or value collected, and `SetValue` on them is refused, as in the other backends.
- **Only showing subtrees are walked.** Children of a node without `SHOWING` are not requested, which skips hidden notebook pages.

## Rejected

- **The `Cache` interface** (`GetItems`): returns nothing for GTK 3 in the observed setup, so it cannot be the only path. It may be worth a first try per application later. Open.
- **The `atspi` crate**: see source 6.
- **zbus 6**: dropped the blocking API used for actions. Unverified beyond its changelog headline, which was read when choosing 5.19.0.
- **One thread per node**: concurrency comes from in-flight calls on one connection, so no extra threads are needed.

## Open

- Measure Qt, Electron and Firefox applications, whose trees are larger. Electron needs accessibility enabled (later work).
- Keyboard input and scrolling by amount need a synthesis path (XTest or the portal), not part of AT-SPI's object model.
- OSWorld harness integration.
