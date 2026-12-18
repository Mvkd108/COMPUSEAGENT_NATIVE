# Windows voice orb motion and hover

Can the orb react smoothly to microphone input without changing click and drag behavior? Microsoft's [WM_TIMER documentation](https://learn.microsoft.com/en-us/windows/win32/winmsg/wm-timer) describes a low-priority window message, so a 16 ms timer targets roughly 60 Hz but does not guarantee frame delivery. The Win32 [Tooltip Controls documentation](https://learn.microsoft.com/en-us/windows/win32/controls/tooltip-controls) describes automatic mouse-message relay with `TTF_SUBCLASS`, including hover delay.

The orb uses elapsed time for its phase, and a critically damped spring for the painted audio level. An exact update for a constant target within each frame avoids frame-rate-dependent damping; capping the spring interval at 100 ms avoids jumping after the UI stalls. The native tooltip is attached to the orb window, hidden when a drag starts, and does not activate the orb. Drag hit-testing and persisted position are unchanged.

A fixed blend at a faster timer would change the response whenever frames were delayed. Moving the window itself through a position spring would lag the pointer and change drag behavior; custom tooltip rendering would duplicate native hover behavior. The spring was tested mathematically; rendered cadence and hover appearance were not measured.
