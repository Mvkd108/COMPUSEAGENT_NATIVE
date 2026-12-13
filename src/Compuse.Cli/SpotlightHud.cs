using System.Runtime.InteropServices;
using Compuse.AgentLoop;
using Compuse.Observer;

namespace Compuse.Cli;

internal sealed class Win32ExternalActionGate : IExternalActionGate
{
    private const uint MbYesNo = 0x00000004;
    private const uint MbIconWarning = 0x00000030;
    private const uint MbDefButton2 = 0x00000100;
    private const uint MbTopMost = 0x00040000;
    private const int IdYes = 6;

    public static readonly Win32ExternalActionGate Instance = new();

    public ValueTask<ExternalActionApprovalDecision> RequestApprovalAsync(
        ExternalActionApprovalRequest request,
        CancellationToken cancellationToken)
    {
        ArgumentNullException.ThrowIfNull(request);
        cancellationToken.ThrowIfCancellationRequested();

        string prompt =
            $"Compuse wants to perform an external action:\n\n"
            + $"Step #{request.StepIndex}: {request.ActionSummary}\n"
            + $"Risk: {request.Risk}\n"
            + $"Correlation: {request.CorrelationId}\n\n"
            + $"Approve this external action? (Default: No)";

        int result = MessageBoxW(
            nint.Zero,
            prompt,
            "Compuse External Action Approval",
            MbYesNo | MbIconWarning | MbDefButton2 | MbTopMost);

        return ValueTask.FromResult(
            result == IdYes
                ? ExternalActionApprovalDecision.Approved
                : ExternalActionApprovalDecision.Denied);
    }

    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern int MessageBoxW(nint hWnd, string lpText, string lpCaption, uint uType);
}

internal static class SpotlightHud
{
    private const int SwRestore = 9;
    private const uint WsOverlapped = 0x00000000;
    private const uint WsCaption = 0x00C00000;
    private const uint WsSysMenu = 0x00080000;
    private const uint WsVisible = 0x10000000;
    private const uint WsChild = 0x40000000;
    private const uint WsVScroll = 0x00200000;
    private const uint WsBorder = 0x00800000;
    private const uint WsExTopMost = 0x00000008;
    private const uint LbsNotify = 0x0001;
    private const uint BsPushButton = 0x00000000;

    private const uint WmCommand = 0x0111;
    private const uint WmClose = 0x0010;
    private const uint WmDestroy = 0x0002;
    private const uint LbAddString = 0x0180;
    private const uint LbGetCurSel = 0x0188;
    private const uint LbResetContent = 0x0184;
    private const int LbnDblClk = 2;

    private const int IdListBox = 2001;
    private const int IdJumpButton = 2002;
    private const int IdTogglePauseButton = 2003;
    private const int IdRefreshButton = 2004;
    private const int IdCloseButton = 2005;

    public static void ShowModal(
        Func<IReadOnlyList<SessionQueueItem>> loadQueue,
        Func<IReadOnlyList<CommitmentRecord>> loadCommitments,
        Func<bool> isPaused,
        Action togglePause)
    {
        using HudWindow window = new(loadQueue, loadCommitments, isPaused, togglePause);
        window.ShowAndRun();
    }

    private sealed class HudWindow : IDisposable
    {
        private readonly Func<IReadOnlyList<SessionQueueItem>> _loadQueue;
        private readonly Func<IReadOnlyList<CommitmentRecord>> _loadCommitments;
        private readonly Func<bool> _isPaused;
        private readonly Action _togglePause;
        private readonly WndProcDelegate _wndProc;
        private readonly string _className;
        private readonly List<ulong> _rowWindowIds = [];
        private nint _hwnd;
        private nint _listBox;
        private bool _disposed;

        public HudWindow(
            Func<IReadOnlyList<SessionQueueItem>> loadQueue,
            Func<IReadOnlyList<CommitmentRecord>> loadCommitments,
            Func<bool> isPaused,
            Action togglePause)
        {
            _loadQueue = loadQueue;
            _loadCommitments = loadCommitments;
            _isPaused = isPaused;
            _togglePause = togglePause;
            _wndProc = WindowProc;
            _className = $"CompuseSpotlightHud_{Guid.NewGuid():N}";
        }

        public void ShowAndRun()
        {
            nint hInstance = GetModuleHandleW(null);
            WndClassEx wndClass = new()
            {
                Size = (uint)Marshal.SizeOf<WndClassEx>(),
                WndProc = Marshal.GetFunctionPointerForDelegate(_wndProc),
                Instance = hInstance,
                Background = 6,
                ClassName = _className
            };

            if (RegisterClassExW(ref wndClass) == 0)
            {
                return;
            }

            const int width = 680;
            const int height = 420;
            int screenW = GetSystemMetrics(0);
            int screenH = GetSystemMetrics(1);
            int x = Math.Max(40, (screenW - width) / 2);
            int y = Math.Max(40, (screenH - height) / 3);

            _hwnd = CreateWindowExW(
                WsExTopMost,
                _className,
                "Compuse Switchboard HUD",
                WsOverlapped | WsCaption | WsSysMenu | WsVisible,
                x,
                y,
                width,
                height,
                nint.Zero,
                nint.Zero,
                hInstance,
                nint.Zero);

            if (_hwnd == nint.Zero)
            {
                return;
            }

            _listBox = CreateWindowExW(
                0,
                "LISTBOX",
                string.Empty,
                WsChild | WsVisible | WsVScroll | WsBorder | LbsNotify,
                12,
                12,
                640,
                310,
                _hwnd,
                (nint)IdListBox,
                hInstance,
                nint.Zero);

            _ = CreateWindowExW(0, "BUTTON", "Jump to Window", WsChild | WsVisible | BsPushButton, 12, 334, 140, 32, _hwnd, (nint)IdJumpButton, hInstance, nint.Zero);
            _ = CreateWindowExW(0, "BUTTON", "Pause / Resume", WsChild | WsVisible | BsPushButton, 162, 334, 140, 32, _hwnd, (nint)IdTogglePauseButton, hInstance, nint.Zero);
            _ = CreateWindowExW(0, "BUTTON", "Refresh", WsChild | WsVisible | BsPushButton, 312, 334, 110, 32, _hwnd, (nint)IdRefreshButton, hInstance, nint.Zero);
            _ = CreateWindowExW(0, "BUTTON", "Close", WsChild | WsVisible | BsPushButton, 542, 334, 110, 32, _hwnd, (nint)IdCloseButton, hInstance, nint.Zero);

            PopulateList();
            _ = SetForegroundWindow(_hwnd);

            while (GetMessageW(out Msg msg, nint.Zero, 0, 0) > 0)
            {
                _ = TranslateMessage(ref msg);
                _ = DispatchMessageW(ref msg);
            }
        }

        public void Dispose()
        {
            if (_disposed)
            {
                return;
            }

            _disposed = true;
            if (_hwnd != nint.Zero)
            {
                _ = DestroyWindow(_hwnd);
                _hwnd = nint.Zero;
            }

            _ = UnregisterClassW(_className, GetModuleHandleW(null));
        }

        private void PopulateList()
        {
            _ = SendMessageW(_listBox, LbResetContent, 0, nint.Zero);
            _rowWindowIds.Clear();

            AddRow($"Status: {(_isPaused() ? "PAUSED" : "ACTIVE")}  |  Ctrl+Alt+P pause/resume  |  Double-click session to jump", 0);

            IReadOnlyList<SessionQueueItem> queue = _loadQueue();
            AddRow($"--- Switchboard Sessions ({queue.Count}) ---", 0);
            foreach (SessionQueueItem item in queue)
            {
                AddRow($"[{item.State}] {item.ProcessName}: {item.WindowTitle} — {item.Reason}", item.WindowId);
            }

            IReadOnlyList<CommitmentRecord> open = _loadCommitments();
            AddRow($"--- Open Commitments ({open.Count}) ---", 0);
            foreach (CommitmentRecord item in open)
            {
                AddRow($"({item.DueHint ?? "no due"}) {item.Counterpart}: {item.TaskSummary}", 0);
            }
        }

        private void AddRow(string text, ulong windowId)
        {
            _rowWindowIds.Add(windowId);
            _ = SendMessageStringW(_listBox, LbAddString, 0, text);
        }

        private void JumpToSelected()
        {
            int index = unchecked((int)SendMessageW(_listBox, LbGetCurSel, 0, nint.Zero));
            if (index >= 0 && index < _rowWindowIds.Count && _rowWindowIds[index] != 0)
            {
                nint target = unchecked((nint)_rowWindowIds[index]);
                _ = ShowWindow(target, SwRestore);
                _ = SetForegroundWindow(target);
                _ = DestroyWindow(_hwnd);
            }
        }

        private nint WindowProc(nint hwnd, uint msg, nuint wParam, nint lParam)
        {
            switch (msg)
            {
                case WmCommand:
                    int controlId = unchecked((int)(wParam & 0xFFFF));
                    int notifyCode = unchecked((int)((wParam >> 16) & 0xFFFF));
                    if (controlId == IdListBox && notifyCode == LbnDblClk)
                    {
                        JumpToSelected();
                    }
                    else if (controlId == IdJumpButton)
                    {
                        JumpToSelected();
                    }
                    else if (controlId == IdTogglePauseButton)
                    {
                        _togglePause();
                        PopulateList();
                    }
                    else if (controlId == IdRefreshButton)
                    {
                        PopulateList();
                    }
                    else if (controlId == IdCloseButton)
                    {
                        _ = DestroyWindow(hwnd);
                    }

                    return nint.Zero;
                case WmClose:
                    _ = DestroyWindow(hwnd);
                    return nint.Zero;
                case WmDestroy:
                    PostQuitMessage(0);
                    return nint.Zero;
                default:
                    return DefWindowProcW(hwnd, msg, wParam, lParam);
            }
        }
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

    [DllImport("user32.dll")]
    private static extern int GetSystemMetrics(int nIndex);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern nint SendMessageW(nint hWnd, uint msg, nuint wParam, nint lParam);

    [DllImport("user32.dll", EntryPoint = "SendMessageW", CharSet = CharSet.Unicode)]
    private static extern nint SendMessageStringW(nint hWnd, uint msg, nuint wParam, string lParam);

    [DllImport("user32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool ShowWindow(nint hWnd, int nCmdShow);

    [DllImport("user32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool SetForegroundWindow(nint hWnd);
}
