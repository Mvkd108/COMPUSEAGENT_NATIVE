# 0033. Window-scoped macOS capture, input and companion UI

- Status: Accepted
- Governs: `compuse-macos` capture, AX input, speech and panel; the associated CLI routing
- Research: [Native desktop integration on macOS](../research/macos-desktop-parity.md)

On recent systems use ScreenCaptureKit to capture one uniquely matched window, not the display. Associate the AX-focused window with a window-server entry by process and frame; reject missing or ambiguous matches. Pictures must remain in memory. Hash a small luminance sample before encoding a bounded overview. Crop at native pixel size before scaling so Retina/4K visual details survive.

The conventional subprocess screenshot has a process startup and filesystem round trip. A native single-window screenshot eliminates both. A continuous capture stream could reduce repeated request latency, but would keep observing between requests and add idle CPU; keeping only a small hash between requests might reduce model bytes but cannot establish unchanged UI. Neither is adopted without a controlled measurement. The existing AX snapshot stays the primary observation path.

For input, use AX semantic actions by default. Gate coordinate input to the current target and screen hit; keep point-to-pixel conversions out of input dispatch. For pointer actions, use the HID event tap with a move event and a short interval between events. Revalidate focus and AX hits after the move and before pressing. Pid-directed mouse posting failed to activate an independently verified Calculator hit; the HID sequence activated it in three consecutive live checks. Keep keyboard posting pid-directed. Use a registered global shortcut rather than full-keyboard interception. The non-activating panel and menu are owned by the AppKit thread. Stop only the managed speech process when interrupted.

Run Job Watches on a tray worker pinned to the application in front when the user submits the watch. Match case-insensitively against AX window titles and the existing filtered snapshot without involving the model. Poll as on Windows rather than depending on unsupported AX notifications or spawning a snapshot process each time.

For GUI credential confirmation, use native Login Handoff. The user operates their own password manager or signs in directly. Do not inject a password-manager shortcut or handle credentials. Cancel by default and explain that returning and selecting Continue approves the pending action; backend sensitive-field guards still apply.

Use CPAL on macOS for bounded in-memory microphone capture. In the loopback comparison its first callback was about three times faster than the AVAudioEngine tap, and its measured callback blocks were shorter. Capture the foreground window on a separate worker after receiving the first audio block; continue if capture is unavailable. Do not ship the BlackHole test driver or change users' audio routing. See the [loopback experiment](../experiments/macos-12h-log.md).

Keep Control–Option–Space for the drawer. Command–Option–Space opened Finder Search and stole focus in live tests with both shared and exclusive Carbon registration. Do not change the user's system shortcut or install a global keyboard monitor to suppress Finder. Use an independent Command–Option–V registration for voice, with the menu item available if registration fails. Apple documents Command–Option–V for app-local operations such as Finder's move and Paste Style; test for system activation separately from conflicts inside those apps.

When a user approves a key or pointer action, permit activation of the attached application before dispatch. Poll the foreground PID through the Process Manager to verify activation and keep the normal focus and hit checks. Unconfirmed dispatch does not activate applications. This avoids relying on cached AppKit focus while the CLI blocks for input or on the return value of an asynchronous activation request.

Bind normalized pointer coordinates to the AX window identity and frame used when planning the batch. Reject a changed window or frame after approval, and reject hits outside that AX window even if they are in the same application. Keep the planned window separate from the latest observation so a verification snapshot or a visual fallback cannot change the target of an already planned click.

When attaching, request Electron accessibility using its documented `AXManualAccessibility` attribute. Ignore unsupported attributes on other applications. Do not request enhanced accessibility in the product for all apps or launch apps with forced process flags. For SwitchApp, use the exact executable name exposed by snapshots and the engine allowlist. Only switch to one unambiguous running, regular app; don't launch apps or use a fuzzy name. Verify foreground activation before replacing the target; keep the handle allocator monotonic so an old reference cannot alias a new app's element.
