using System.ComponentModel;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using Compuse.Observer;

namespace Compuse.Cli;

internal static class WindowsTrayCompanion
{
    private const uint WmDestroy = 0x0002;
    private const uint WmCommand = 0x0111;
    private const uint WmHotkey = 0x0312;
    private const uint WmTrayCallback = 0x8000 + 1;
    private const uint WmLButtonDblClk = 0x0203;
    private const uint WmRButtonUp = 0x0205;

    private const uint ModAlt = 0x0001;
    private const uint ModControl = 0x0002;
    private const uint VkP = 0x50;
    private const uint VkS = 0x53;

    private const int HotkeyTogglePause = 1;
    private const int HotkeyShowSwitchboard = 2;

    private const uint MenuTogglePause = 1001;
    private const uint MenuShowSwitchboard = 1002;
    private const uint MenuShowCommitments = 1003;
    private const uint MenuShowDigest = 1004;
    private const uint MenuQuit = 1099;

    private const uint NimAdd = 0x00000000;
    private const uint NimModify = 0x00000001;
    private const uint NimDelete = 0x00000002;

    private const uint NifMessage = 0x00000001;
    private const uint NifIcon = 0x00000002;
    private const uint NifTip = 0x00000004;
    private const uint NifInfo = 0x00000010;

    private const uint NiifInfo = 0x00000001;
    private const uint MfString = 0x00000000;
    private const uint MfSeparator = 0x00000800;
    private const uint TpmRightButton = 0x0002;
    private const uint TpmReturnCmd = 0x0100;
    private const int IdiApplication = 32512;

    internal static async Task<int> RunAsync(
        IReadOnlyList<string> args,
        Stream stdout,
        TextWriter stderr,
        CancellationToken cancellationToken)
    {
        bool showHelp = false;
        bool enable = false;
        bool startPaused = false;
        string? dataDir = null;
        string? pipeName = null;
        int? autoExitMs = null;
        List<string> allow = [];
        List<string> exclude = [];

        for (int index = 1; index < args.Count; index++)
        {
            string token = args[index];
            switch (token)
            {
                case "-h":
                case "--help":
                    showHelp = true;
                    break;
                case "--enable":
                    enable = true;
                    break;
                case "--pause":
                    startPaused = true;
                    break;
                case "--data-dir":
                    if (index + 1 >= args.Count)
                    {
                        stderr.WriteLine("--data-dir requires a directory path.");
                        return CliApplication.ExitInvalid;
                    }

                    dataDir = args[++index];
                    break;
                case "--pipe":
                    if (index + 1 >= args.Count)
                    {
                        stderr.WriteLine("--pipe requires a pipe name.");
                        return CliApplication.ExitInvalid;
                    }

                    pipeName = args[++index];
                    break;
                case "--allow":
                    if (index + 1 >= args.Count)
                    {
                        stderr.WriteLine("--allow requires a process name.");
                        return CliApplication.ExitInvalid;
                    }

                    allow.Add(args[++index]);
                    break;
                case "--exclude":
                    if (index + 1 >= args.Count)
                    {
                        stderr.WriteLine("--exclude requires a process name.");
                        return CliApplication.ExitInvalid;
                    }

                    exclude.Add(args[++index]);
                    break;
                case "--auto-exit-ms":
                    if (index + 1 >= args.Count
                        || !int.TryParse(args[++index], NumberStyles.Integer, CultureInfo.InvariantCulture, out int parsedMs)
                        || parsedMs <= 0)
                    {
                        stderr.WriteLine("--auto-exit-ms must be a positive integer.");
                        return CliApplication.ExitInvalid;
                    }

                    autoExitMs = parsedMs;
                    break;
                default:
                    stderr.WriteLine($"Unknown launch option: {token}");
                    return CliApplication.ExitInvalid;
            }
        }

        if (showHelp)
        {
            stderr.WriteLine("Usage: compuse launch --enable [--pause] [--data-dir <dir>] [--pipe <name>] [--allow <process>]... [--exclude <process>]...");
            stderr.WriteLine("  Launches the Compuse Companion in the Windows system tray with Ctrl+Alt+P (pause/resume) and Ctrl+Alt+S (Spotlight HUD).");
            return CliApplication.ExitOk;
        }

        if (!enable)
        {
            stderr.WriteLine("Observation is off by default. Pass --enable to launch the Compuse Companion tray observer.");
            return CliApplication.ExitRefused;
        }

        string resolvedDataDir = string.IsNullOrWhiteSpace(dataDir)
            ? Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Compuse")
            : Path.GetFullPath(dataDir);
        _ = Directory.CreateDirectory(resolvedDataDir);

        string resolvedPipe = string.IsNullOrWhiteSpace(pipeName)
            ? CompuseDaemonServer.DefaultPipeName()
            : pipeName.Trim();

        CompuseConfig config = CompuseConfig.LoadOrDefault(Path.Combine(resolvedDataDir, "config.json"));
        string timelinePath = Path.Combine(resolvedDataDir, "timeline.dpapi");
        string commitmentsPath = Path.Combine(resolvedDataDir, "commitments.dpapi");
        string hooksPath = Path.Combine(resolvedDataDir, "hooks.dpapi");

        ObserverPolicy basePolicy = ObserverPolicy.DefaultDeveloperSwitchboard(isEnabled: true, isPaused: startPaused);
        IReadOnlyList<string> effectiveAllowed = allow.Count > 0
            ? allow
            : (config.AllowedProcesses is { Count: > 0 } ? config.AllowedProcesses : basePolicy.AllowedProcessNames.ToArray());
        IReadOnlyList<string> effectiveExcluded = exclude.Count > 0
            ? exclude
            : (config.ExcludedProcesses ?? []);

        ObserverPolicy initialPolicy = new(
            isEnabled: true,
            isPaused: startPaused,
            allowedProcessNames: effectiveAllowed,
            excludedProcessNames: effectiveExcluded);

        IndexedDpapiTimelineStore timelineStore = new(timelinePath);
        if (config.RetentionDays > 0)
        {
            _ = timelineStore.PruneOlderThan(DateTimeOffset.UtcNow.AddDays(-config.RetentionDays));
        }

        DpapiCommitmentStore commitmentStore = new(commitmentsPath);
        DpapiAgentHookStore hookStore = new(hooksPath);
        CommitmentTracker commitmentTracker = new(commitmentStore);
        SessionSwitchboard switchboard = new(WindowsAccessibilityWindowTextSource.Instance, timelineStore, hookStore);

        using StreamWriter writer = new(stdout, new UTF8Encoding(encoderShouldEmitUTF8Identifier: false), leaveOpen: true);
        writer.WriteLine($"companion_status={(startPaused ? "paused" : "active")}");
        writer.WriteLine($"data_dir={resolvedDataDir}");
        writer.WriteLine($"pipe={resolvedPipe}");
        writer.WriteLine("hotkeys=Ctrl+Alt+P(pause/resume),Ctrl+Alt+S(switchboard)");
        writer.Flush();

        using CancellationTokenSource linkedCts = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
        if (autoExitMs is int ms)
        {
            linkedCts.CancelAfter(ms);
        }

        TrayHost? activeHost = null;
        await using CompuseDaemonServer daemonServer = new(
            resolvedPipe,
            async (request, ct) =>
            {
                string cmd = request.Command.Trim().ToLowerInvariant();
                switch (cmd)
                {
                    case "status":
                        return new DaemonResponse(
                            true,
                            "ok",
                            JsonSerializer.Serialize(new
                            {
                                paused = activeHost?.IsPaused ?? startPaused,
                                entries = timelineStore.EntryCount,
                                openCommitments = commitmentStore.List(includeClosed: false).Count
                            }));
                    case "pause":
                        activeHost?.SetPaused(true);
                        return new DaemonResponse(true, "paused", "{}");
                    case "resume":
                        activeHost?.SetPaused(false);
                        return new DaemonResponse(true, "active", "{}");
                    case "switchboard":
                        ObserverPolicy p = activeHost?.CurrentPolicy ?? initialPolicy;
                        IReadOnlyList<SessionQueueItem> queue = await switchboard.PollQueueAsync(p, ct).ConfigureAwait(false);
                        return new DaemonResponse(true, "ok", JsonSerializer.Serialize(queue));
                    case "commitments":
                        return new DaemonResponse(true, "ok", JsonSerializer.Serialize(commitmentStore.List(includeClosed: false)));
                    case "digest":
                        DailyDigestReport digest = DailyDigestBuilder.Build(timelineStore, commitmentStore);
                        return new DaemonResponse(true, "ok", JsonSerializer.Serialize(new { digest.StandUpMarkdown }));
                    case "recall":
                        IReadOnlyList<TimelineEntry> recalled = timelineStore.Recall(request.Query, maxResults: 25);
                        return new DaemonResponse(true, "ok", JsonSerializer.Serialize(recalled));
                    case "shutdown":
                        await linkedCts.CancelAsync().ConfigureAwait(false);
                        return new DaemonResponse(true, "shutting_down", "{}");
                    default:
                        return new DaemonResponse(false, "unknown_command", "{}");
                }
            });

        TaskCompletionSource<int> completion = new(TaskCreationOptions.RunContinuationsAsynchronously);
        Thread uiThread = new(() =>
        {
            try
            {
                using TrayHost host = new(
                    initialPolicy,
                    timelineStore,
                    commitmentStore,
                    commitmentTracker,
                    switchboard);
                activeHost = host;
                host.RunMessageLoop(linkedCts.Token);
                _ = completion.TrySetResult(CliApplication.ExitOk);
            }
            catch (Exception ex)
            {
                stderr.WriteLine($"Compuse Companion failed: {ex.Message}");
                _ = completion.TrySetResult(CliApplication.ExitFailed);
            }
            finally
            {
                activeHost = null;
            }
        })
        {
            IsBackground = false,
            Name = "CompuseTrayHost"
        };
        uiThread.SetApartmentState(ApartmentState.STA);
        uiThread.Start();

        return await completion.Task.ConfigureAwait(false);
    }

    private sealed class TrayHost : IDisposable
    {
        private readonly ITimelineStore _timelineStore;
        private readonly DpapiCommitmentStore _commitmentStore;
        private readonly CommitmentTracker _commitmentTracker;
        private readonly SessionSwitchboard _switchboard;
        private readonly WindowsUiaEventObserver _observer;
        private readonly WndProcDelegate _wndProc;
        private readonly string _className;
        private volatile ObserverPolicy _policy;
        private nint _hwnd;
        private bool _trayAdded;
        private bool _disposed;

        public TrayHost(
            ObserverPolicy initialPolicy,
            ITimelineStore timelineStore,
            DpapiCommitmentStore commitmentStore,
            CommitmentTracker commitmentTracker,
            SessionSwitchboard switchboard)
        {
            _policy = initialPolicy;
            _timelineStore = timelineStore;
            _commitmentStore = commitmentStore;
            _commitmentTracker = commitmentTracker;
            _switchboard = switchboard;
            _observer = new WindowsUiaEventObserver(timelineStore);
            _wndProc = WindowProc;
            _className = $"CompuseCompanionWindow_{Guid.NewGuid():N}";
        }

        public bool IsPaused => _policy.IsPaused;

        public ObserverPolicy CurrentPolicy => _policy;

        public void SetPaused(bool paused)
        {
            _policy = new ObserverPolicy(
                isEnabled: true,
                isPaused: paused,
                allowedProcessNames: _policy.AllowedProcessNames,
                excludedProcessNames: _policy.ExcludedProcessNames);
            _observer.UpdatePolicy(_policy);
            UpdateTrayTooltip();
        }

        public void RunMessageLoop(CancellationToken cancellationToken)
        {
            nint hInstance = GetModuleHandleW(null);
            WndClassEx windowClass = new()
            {
                Size = (uint)Marshal.SizeOf<WndClassEx>(),
                WndProc = Marshal.GetFunctionPointerForDelegate(_wndProc),
                Instance = hInstance,
                ClassName = _className
            };

            ushort atom = RegisterClassExW(ref windowClass);
            if (atom == 0)
            {
                throw new Win32Exception(Marshal.GetLastWin32Error(), "RegisterClassExW failed.");
            }

            _hwnd = CreateWindowExW(
                0,
                _className,
                "Compuse Companion",
                0,
                0,
                0,
                0,
                0,
                nint.Zero,
                nint.Zero,
                hInstance,
                nint.Zero);

            if (_hwnd == nint.Zero)
            {
                throw new Win32Exception(Marshal.GetLastWin32Error(), "CreateWindowExW failed.");
            }

            AddTrayIcon();
            _ = RegisterHotKey(_hwnd, HotkeyTogglePause, ModControl | ModAlt, VkP);
            _ = RegisterHotKey(_hwnd, HotkeyShowSwitchboard, ModControl | ModAlt, VkS);

            _observer.StartObserving(_policy, OnObservedUiEvent);
            ShowBalloon(
                "Compuse Companion",
                _policy.IsPaused
                    ? "Started paused. Press Ctrl+Alt+P to resume."
                    : "Active (accessibility text only, DPAPI encrypted). Press Ctrl+Alt+P to pause.");

            using CancellationTokenRegistration cancelRegistration = cancellationToken.Register(() =>
            {
                if (_hwnd != nint.Zero)
                {
                    _ = PostMessageW(_hwnd, WmCommand, (nuint)MenuQuit, nint.Zero);
                }
            });

            while (GetMessageW(out Msg message, nint.Zero, 0, 0) > 0)
            {
                _ = TranslateMessage(ref message);
                _ = DispatchMessageW(ref message);
            }
        }

        public void Dispose()
        {
            if (_disposed)
            {
                return;
            }

            _disposed = true;
            _observer.Dispose();

            if (_hwnd != nint.Zero)
            {
                _ = UnregisterHotKey(_hwnd, HotkeyTogglePause);
                _ = UnregisterHotKey(_hwnd, HotkeyShowSwitchboard);
                if (_trayAdded)
                {
                    NotifyIconData data = CreateBaseIconData();
                    _ = Shell_NotifyIconW(NimDelete, ref data);
                    _trayAdded = false;
                }

                _ = DestroyWindow(_hwnd);
                _hwnd = nint.Zero;
            }

            _ = UnregisterClassW(_className, GetModuleHandleW(null));
        }

        private void OnObservedUiEvent(ObservedUiEvent uiEvent)
        {
            TimelineEntry entry = new(
                Guid.NewGuid(),
                uiEvent.ObservedAtUtc,
                uiEvent.ProcessName,
                uiEvent.WindowTitle,
                Workstream: null,
                uiEvent.RedactedText,
                IsUntrustedScreenData: true);

            CommitmentRecord? updated = _commitmentTracker.ProcessEntry(entry);
            if (updated is not null)
            {
                string title = updated.Status == CommitmentStatus.ClosedByObservation
                    ? "Commitment Closed"
                    : "Commitment Detected";
                string body = updated.Status == CommitmentStatus.ClosedByObservation
                    ? $"Closed for {updated.Counterpart}: {updated.TaskSummary}"
                    : $"{updated.Counterpart} ({updated.DueHint ?? "no due date"}): {updated.TaskSummary}";
                ShowBalloon(title, body);
            }
        }

        private nint WindowProc(nint hwnd, uint msg, nuint wParam, nint lParam)
        {
            switch (msg)
            {
                case WmHotkey:
                    int hotkeyId = unchecked((int)wParam);
                    if (hotkeyId == HotkeyTogglePause)
                    {
                        TogglePause();
                    }
                    else if (hotkeyId == HotkeyShowSwitchboard)
                    {
                        ShowSwitchboardBalloon();
                    }

                    return nint.Zero;
                case WmTrayCallback:
                    uint mouseMsg = unchecked((uint)lParam);
                    if (mouseMsg == WmRButtonUp)
                    {
                        ShowContextMenu();
                    }
                    else if (mouseMsg == WmLButtonDblClk)
                    {
                        ShowSwitchboardBalloon();
                    }

                    return nint.Zero;
                case WmCommand:
                    uint commandId = unchecked((uint)wParam) & 0xFFFF;
                    HandleMenuCommand(commandId);
                    return nint.Zero;
                case WmDestroy:
                    PostQuitMessage(0);
                    return nint.Zero;
                default:
                    return DefWindowProcW(hwnd, msg, wParam, lParam);
            }
        }

        private void HandleMenuCommand(uint commandId)
        {
            switch (commandId)
            {
                case MenuTogglePause:
                    TogglePause();
                    break;
                case MenuShowSwitchboard:
                    ShowSwitchboardBalloon();
                    break;
                case MenuShowCommitments:
                    ShowCommitmentsBalloon();
                    break;
                case MenuShowDigest:
                    ShowDigestBalloon();
                    break;
                case MenuQuit:
                    PostQuitMessage(0);
                    break;
            }
        }

        private void TogglePause()
        {
            _policy = new ObserverPolicy(
                isEnabled: true,
                isPaused: !_policy.IsPaused,
                allowedProcessNames: _policy.AllowedProcessNames,
                excludedProcessNames: _policy.ExcludedProcessNames);
            _observer.UpdatePolicy(_policy);
            UpdateTrayTooltip();
            ShowBalloon(
                "Compuse Companion",
                _policy.IsPaused ? "Observation PAUSED (Ctrl+Alt+P to resume)." : "Observation ACTIVE.");
        }

        private void ShowSwitchboardBalloon()
        {
            SpotlightHud.ShowModal(
                () => _policy.IsPaused
                    ? []
                    : _switchboard.PollQueueAsync(_policy, CancellationToken.None).GetAwaiter().GetResult(),
                () => _commitmentStore.List(includeClosed: false),
                () => _policy.IsPaused,
                TogglePause);
        }

        private void ShowCommitmentsBalloon()
        {
            IReadOnlyList<CommitmentRecord> open = _commitmentStore.List(includeClosed: false);
            if (open.Count == 0)
            {
                ShowBalloon("Compuse Commitments", "No open commitments.");
                return;
            }

            CommitmentRecord first = open[0];
            ShowBalloon(
                $"Open Commitments ({open.Count})",
                $"{first.Counterpart} ({first.DueHint ?? "no due date"}): {first.TaskSummary}");
        }

        private void ShowDigestBalloon()
        {
            DailyDigestReport digest = DailyDigestBuilder.Build(_timelineStore, _commitmentStore);
            ShowBalloon(
                "Compuse Daily Digest",
                $"Events: {digest.ObservedEventsCount} | Closed: {digest.ClosedCommitments.Count} | Open: {digest.OpenCommitments.Count} | Warnings: {digest.Warnings.Count}");
        }

        private void ShowContextMenu()
        {
            nint menu = CreatePopupMenu();
            if (menu == nint.Zero)
            {
                return;
            }

            try
            {
                _ = AppendMenuW(menu, MfString, MenuTogglePause, _policy.IsPaused ? "Resume Observer (Ctrl+Alt+P)" : "Pause Observer (Ctrl+Alt+P)");
                _ = AppendMenuW(menu, MfString, MenuShowSwitchboard, "Check Switchboard (Ctrl+Alt+S)");
                _ = AppendMenuW(menu, MfString, MenuShowCommitments, "Show Open Commitments");
                _ = AppendMenuW(menu, MfString, MenuShowDigest, "Show Daily Digest");
                _ = AppendMenuW(menu, MfSeparator, 0, null);
                _ = AppendMenuW(menu, MfString, MenuQuit, "Quit Compuse Companion");

                _ = GetCursorPos(out Point cursor);
                _ = SetForegroundWindow(_hwnd);
                uint selected = TrackPopupMenu(menu, TpmRightButton | TpmReturnCmd, cursor.X, cursor.Y, 0, _hwnd, nint.Zero);
                if (selected != 0)
                {
                    HandleMenuCommand(selected);
                }
            }
            finally
            {
                _ = DestroyMenu(menu);
            }
        }

        private void AddTrayIcon()
        {
            NotifyIconData data = CreateBaseIconData();
            data.Flags = NifMessage | NifIcon | NifTip;
            data.CallbackMessage = WmTrayCallback;
            data.Icon = LoadIconW(nint.Zero, (nint)IdiApplication);
            data.Tip = CurrentTooltip();
            _trayAdded = Shell_NotifyIconW(NimAdd, ref data);
        }

        private void UpdateTrayTooltip()
        {
            if (!_trayAdded)
            {
                return;
            }

            NotifyIconData data = CreateBaseIconData();
            data.Flags = NifTip;
            data.Tip = CurrentTooltip();
            _ = Shell_NotifyIconW(NimModify, ref data);
        }

        private void ShowBalloon(string title, string message)
        {
            if (!_trayAdded)
            {
                return;
            }

            NotifyIconData data = CreateBaseIconData();
            data.Flags = NifInfo;
            data.InfoFlags = NiifInfo;
            data.InfoTitle = Truncate(title, 63);
            data.Info = Truncate(message, 255);
            _ = Shell_NotifyIconW(NimModify, ref data);
        }

        private NotifyIconData CreateBaseIconData() =>
            new()
            {
                Size = (uint)Marshal.SizeOf<NotifyIconData>(),
                Hwnd = _hwnd,
                Id = 1
            };

        private string CurrentTooltip() =>
            _policy.IsPaused
                ? "Compuse Companion - PAUSED (Ctrl+Alt+P)"
                : "Compuse Companion - Active (Ctrl+Alt+P)";

        private static string Truncate(string value, int maxLength) =>
            value.Length <= maxLength ? value : value[..maxLength];
    }

    private delegate nint WndProcDelegate(nint hwnd, uint msg, nuint wParam, nint lParam);

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct WndClassEx
    {
        public uint Size;
        public uint Style;
        public nint WndProc;
        public int ClassExtra;
        public int WindowExtra;
        public nint Instance;
        public nint Icon;
        public nint Cursor;
        public nint Background;
        public string? MenuName;
        public string ClassName;
        public nint IconSmall;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct Point
    {
        public int X;
        public int Y;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct Msg
    {
        public nint Hwnd;
        public uint Message;
        public nuint WParam;
        public nint LParam;
        public uint Time;
        public Point Pt;
        public uint Private;
    }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct NotifyIconData
    {
        public uint Size;
        public nint Hwnd;
        public uint Id;
        public uint Flags;
        public uint CallbackMessage;
        public nint Icon;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)]
        public string Tip;
        public uint State;
        public uint StateMask;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 256)]
        public string Info;
        public uint TimeoutOrVersion;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 64)]
        public string InfoTitle;
        public uint InfoFlags;
        public Guid GuidItem;
        public nint BalloonIcon;
    }

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern nint GetModuleHandleW(string? lpModuleName);

    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern ushort RegisterClassExW(ref WndClassEx lpwcx);

    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool UnregisterClassW(string lpClassName, nint hInstance);

    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern nint CreateWindowExW(
        uint dwExStyle,
        string lpClassName,
        string lpWindowName,
        uint dwStyle,
        int x,
        int y,
        int nWidth,
        int nHeight,
        nint hWndParent,
        nint hMenu,
        nint hInstance,
        nint lpParam);

    [DllImport("user32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool DestroyWindow(nint hWnd);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern nint DefWindowProcW(nint hWnd, uint msg, nuint wParam, nint lParam);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern int GetMessageW(out Msg lpMsg, nint hWnd, uint wMsgFilterMin, uint wMsgFilterMax);

    [DllImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool TranslateMessage(ref Msg lpMsg);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern nint DispatchMessageW(ref Msg lpMsg);

    [DllImport("user32.dll")]
    private static extern void PostQuitMessage(int nExitCode);

    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool PostMessageW(nint hWnd, uint msg, nuint wParam, nint lParam);

    [DllImport("user32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool RegisterHotKey(nint hWnd, int id, uint fsModifiers, uint vk);

    [DllImport("user32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool UnregisterHotKey(nint hWnd, int id);

    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern nint LoadIconW(nint hInstance, nint lpIconName);

    [DllImport("shell32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool Shell_NotifyIconW(uint dwMessage, ref NotifyIconData lpData);

    [DllImport("user32.dll", SetLastError = true)]
    private static extern nint CreatePopupMenu();

    [DllImport("user32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool DestroyMenu(nint hMenu);

    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool AppendMenuW(nint hMenu, uint uFlags, nuint uIDNewItem, string? lpNewItem);

    [DllImport("user32.dll", SetLastError = true)]
    private static extern uint TrackPopupMenu(
        nint hMenu,
        uint uFlags,
        int x,
        int y,
        int nReserved,
        nint hWnd,
        nint prcRect);

    [DllImport("user32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool GetCursorPos(out Point lpPoint);

    [DllImport("user32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool SetForegroundWindow(nint hWnd);
}
