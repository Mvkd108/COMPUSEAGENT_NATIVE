# 0033. Window-scoped macOS capture, input and companion UI

- Status: Accepted
- Governs: `compuse-macos` capture, AX input, speech and panel; the associated CLI routing
- Research: [Native desktop integration on macOS](../research/macos-desktop-parity.md)

On recent systems use ScreenCaptureKit to capture one uniquely matched window, not the display. Associate the AX-focused window with a window-server entry by process and frame; reject missing or ambiguous matches. Pictures must remain in memory. Hash a small luminance sample before encoding a bounded overview. Crop at native pixel size before scaling so Retina/4K visual details survive.

The conventional subprocess screenshot has a process startup and filesystem round trip. A native single-window screenshot eliminates both. A continuous capture stream could reduce repeated request latency, but would keep observing between requests and add idle CPU; keeping only a small hash between requests might reduce model bytes but cannot establish unchanged UI. Neither is adopted without a controlled measurement. The existing AX snapshot stays the primary observation path.

For input, use AX semantic actions by default. Gate coordinate input to the current target and screen hit; keep point-to-pixel conversions out of input dispatch. Use a registered global shortcut rather than full-keyboard interception. The non-activating panel and menu are owned by the AppKit thread. Stop only the managed speech process when interrupted.
