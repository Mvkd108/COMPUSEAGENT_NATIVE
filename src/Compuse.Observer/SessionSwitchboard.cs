using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
using Interop.UIAutomationClient;

namespace Compuse.Observer;

public enum SessionAttentionState
{
    Idle = 0,
    Running = 1,
    Finished = 2,
    Failed = 3,
    WaitingForInput = 4,
    WaitingForApproval = 5
}

public sealed record ObservedWindowText(
    uint Pid,
    ulong WindowId,
    string ProcessName,
    string? ExecutablePath,
    string WindowTitle,
    string RedactedText,
    DateTimeOffset ObservedAtUtc);

public sealed record SessionQueueItem(
    uint Pid,
    ulong WindowId,
    string ProcessName,
    string WindowTitle,
    SessionAttentionState State,
    int Priority,
    string Reason,
    DateTimeOffset ObservedAtUtc);

public interface IWindowTextSource
{
    public Task<IReadOnlyList<ObservedWindowText>> CaptureAllowedWindowsAsync(
        ObserverPolicy policy,
        CancellationToken cancellationToken);
}

public static class SessionStateClassifier
{
    private static readonly string[] ApprovalMarkers =
    [
        "approve",
        "allow once",
        "allow always",
        "permission required",
        "confirm",
        "proceed?",
        "[y/n]",
        "(y/n)"
    ];

    private static readonly string[] InputMarkers =
    [
        "waiting for input",
        "input required",
        "enter your",
        "asking whether",
        "which option",
        "press any key"
    ];

    private static readonly string[] FailureMarkers =
    [
        "build failed",
        "failed:",
        "unhandled exception",
        "fatal:",
        "error cs",
        "exit code 1",
        "required steps failed"
    ];

    private static readonly string[] RunningMarkers =
    [
        "running",
        "building",
        "compiling",
        "restoring",
        "thinking",
        "working"
    ];

    private static readonly string[] FinishedMarkers =
    [
        "all required steps passed",
        "build succeeded",
        "completed",
        "finished"
    ];

    public static (SessionAttentionState State, int Priority, string Reason) Classify(string windowTitle, string redactedText)
    {
        string combined = $"{windowTitle}\n{redactedText}";

        if (ContainsAny(combined, ApprovalMarkers, out string? approvalHit))
        {
            return (SessionAttentionState.WaitingForApproval, 100, $"Waiting for approval ({approvalHit}).");
        }

        if (ContainsAny(combined, InputMarkers, out string? inputHit))
        {
            return (SessionAttentionState.WaitingForInput, 90, $"Waiting for input ({inputHit}).");
        }

        if (ContainsAny(combined, FailureMarkers, out string? failureHit))
        {
            return (SessionAttentionState.Failed, 80, $"Failure detected ({failureHit}).");
        }

        if (ContainsAny(combined, FinishedMarkers, out string? finishedHit))
        {
            return (SessionAttentionState.Finished, 50, $"Completed ({finishedHit}).");
        }

        if (ContainsAny(combined, RunningMarkers, out string? runningHit))
        {
            return (SessionAttentionState.Running, 20, $"In progress ({runningHit}).");
        }

        return (SessionAttentionState.Idle, 10, "Idle.");
    }

    private static bool ContainsAny(string text, string[] markers, out string? matched)
    {
        foreach (string marker in markers)
        {
            if (text.Contains(marker, StringComparison.OrdinalIgnoreCase))
            {
                matched = marker;
                return true;
            }
        }

        matched = null;
        return false;
    }
}

public sealed class SessionSwitchboard
{
    private readonly IWindowTextSource _windowTextSource;
    private readonly ITimelineStore? _timelineStore;
    private readonly IAgentHookStore? _hookStore;

    public SessionSwitchboard(
        IWindowTextSource windowTextSource,
        ITimelineStore? timelineStore = null,
        IAgentHookStore? hookStore = null)
    {
        ArgumentNullException.ThrowIfNull(windowTextSource);
        _windowTextSource = windowTextSource;
        _timelineStore = timelineStore;
        _hookStore = hookStore;
    }

    public async Task<IReadOnlyList<SessionQueueItem>> PollQueueAsync(
        ObserverPolicy policy,
        CancellationToken cancellationToken)
    {
        ArgumentNullException.ThrowIfNull(policy);

        if (!policy.IsEnabled || policy.IsPaused)
        {
            return [];
        }

        IReadOnlyList<ObservedWindowText> windows = await _windowTextSource.CaptureAllowedWindowsAsync(policy, cancellationToken);
        List<SessionQueueItem> queue = new(windows.Count);

        foreach (ObservedWindowText window in windows)
        {
            if (!policy.IsProcessObserved(window.ProcessName))
            {
                continue;
            }

            string safeTitle = TextRedactor.Redact(window.WindowTitle).RedactedText;
            string safeText = TextRedactor.Redact(window.RedactedText).RedactedText;

            (SessionAttentionState state, int priority, string reason) = SessionStateClassifier.Classify(safeTitle, safeText);

            _timelineStore?.Append(new TimelineEntry(
                Guid.NewGuid(),
                window.ObservedAtUtc,
                window.ProcessName,
                safeTitle,
                Workstream: null,
                safeText,
                IsUntrustedScreenData: true));

            queue.Add(new SessionQueueItem(
                window.Pid,
                window.WindowId,
                window.ProcessName,
                safeTitle,
                state,
                priority,
                reason,
                window.ObservedAtUtc));
        }

        if (_hookStore is not null)
        {
            IReadOnlyList<AgentHookEvent> hooks = _hookStore.GetLatestPerSession();
            foreach (AgentHookEvent hook in hooks)
            {
                string safeTitle = TextRedactor.Redact(hook.Title).RedactedText;
                string safeReason = TextRedactor.Redact(hook.Reason).RedactedText;
                int priority = PriorityForState(hook.State);

                queue.Add(new SessionQueueItem(
                    hook.Pid,
                    WindowId: 0,
                    $"hook:{hook.Source}",
                    safeTitle,
                    hook.State,
                    priority,
                    $"[hook:{hook.SessionId}] {safeReason}",
                    hook.RecordedAtUtc));
            }
        }

        return queue
            .OrderByDescending(static item => item.Priority)
            .ThenByDescending(static item => item.ObservedAtUtc)
            .ToArray();
    }

    private static int PriorityForState(SessionAttentionState state) =>
        state switch
        {
            SessionAttentionState.WaitingForApproval => 100,
            SessionAttentionState.WaitingForInput => 90,
            SessionAttentionState.Failed => 80,
            SessionAttentionState.Finished => 50,
            SessionAttentionState.Running => 20,
            _ => 10
        };
}

public sealed class WindowsAccessibilityWindowTextSource : IWindowTextSource
{
    private const int MaxCapturedCharsPerWindow = 4096;

    public static readonly WindowsAccessibilityWindowTextSource Instance = new();

    public Task<IReadOnlyList<ObservedWindowText>> CaptureAllowedWindowsAsync(
        ObserverPolicy policy,
        CancellationToken cancellationToken)
    {
        ArgumentNullException.ThrowIfNull(policy);
        cancellationToken.ThrowIfCancellationRequested();

        if (!policy.IsEnabled || policy.IsPaused)
        {
            return Task.FromResult<IReadOnlyList<ObservedWindowText>>([]);
        }

        List<nint> handles = [];
        _ = EnumWindows((hwnd, _) =>
        {
            if (IsWindowVisible(hwnd))
            {
                handles.Add(hwnd);
            }

            return true;
        }, nint.Zero);

        List<ObservedWindowText> results = [];
        DateTimeOffset now = DateTimeOffset.UtcNow;

        foreach (nint hwnd in handles)
        {
            cancellationToken.ThrowIfCancellationRequested();

            _ = GetWindowThreadProcessId(hwnd, out uint pid);
            if (pid == 0)
            {
                continue;
            }

            string? processName = TryGetProcessName(pid);
            if (!policy.IsProcessObserved(processName))
            {
                continue;
            }

            string rawTitle = ReadWindowTitle(hwnd);
            if (string.IsNullOrWhiteSpace(rawTitle))
            {
                continue;
            }

            string rawText = TryReadAccessibleText(hwnd);
            string redactedTitle = TextRedactor.Redact(rawTitle).RedactedText;
            string redactedText = TextRedactor.Redact(rawText).RedactedText;

            results.Add(new ObservedWindowText(
                pid,
                unchecked((ulong)hwnd),
                processName!,
                ExecutablePath: null,
                redactedTitle,
                redactedText,
                now));
        }

        return Task.FromResult<IReadOnlyList<ObservedWindowText>>(results);
    }

    private static string? TryGetProcessName(uint pid)
    {
        try
        {
            using Process process = Process.GetProcessById(checked((int)pid));
            return process.ProcessName;
        }
        catch (Exception)
        {
            return null;
        }
    }

    private static string ReadWindowTitle(nint hwnd)
    {
        int length = GetWindowTextLengthW(hwnd);
        if (length <= 0)
        {
            return string.Empty;
        }

        char[] buffer = new char[length + 1];
        int copied = GetWindowTextW(hwnd, buffer, buffer.Length);
        return copied > 0 ? new string(buffer, 0, copied) : string.Empty;
    }

    private static string TryReadAccessibleText(nint hwnd)
    {
        try
        {
            CUIAutomation uia = new();
            IUIAutomationElement? root = null;
            try
            {
                root = uia.ElementFromHandle(hwnd);
                if (root is null || root.CurrentIsPassword != 0)
                {
                    return string.Empty;
                }

                StringBuilder builder = new();
                AppendPatternText(root, builder);

                if (builder.Length == 0)
                {
                    IUIAutomationCondition? trueCondition = uia.CreateTrueCondition();
                    IUIAutomationElementArray? children = root.FindAll(TreeScope.TreeScope_Children, trueCondition);
                    if (children is not null)
                    {
                        try
                        {
                            int count = Math.Min(children.Length, 16);
                            for (int index = 0; index < count && builder.Length < MaxCapturedCharsPerWindow; index++)
                            {
                                IUIAutomationElement? child = children.GetElement(index);
                                if (child is null)
                                {
                                    continue;
                                }

                                try
                                {
                                    if (child.CurrentIsPassword != 0)
                                    {
                                        continue;
                                    }

                                    AppendPatternText(child, builder);
                                }
                                finally
                                {
                                    _ = Marshal.FinalReleaseComObject(child);
                                }
                            }
                        }
                        finally
                        {
                            _ = Marshal.FinalReleaseComObject(children);
                        }
                    }

                    if (trueCondition is not null)
                    {
                        _ = Marshal.FinalReleaseComObject(trueCondition);
                    }
                }

                string text = builder.ToString();
                return text.Length > MaxCapturedCharsPerWindow
                    ? text[^MaxCapturedCharsPerWindow..]
                    : text;
            }
            finally
            {
                if (root is not null)
                {
                    _ = Marshal.FinalReleaseComObject(root);
                }

                _ = Marshal.FinalReleaseComObject(uia);
            }
        }
        catch (Exception)
        {
            return string.Empty;
        }
    }

    private static void AppendPatternText(IUIAutomationElement element, StringBuilder builder)
    {
        if (element.GetCurrentPattern(10014) is IUIAutomationTextPattern textPattern)
        {
            try
            {
                IUIAutomationTextRange? range = textPattern.DocumentRange;
                if (range is not null)
                {
                    try
                    {
                        string text = range.GetText(MaxCapturedCharsPerWindow) ?? string.Empty;
                        if (!string.IsNullOrWhiteSpace(text))
                        {
                            _ = builder.AppendLine(text);
                        }
                    }
                    finally
                    {
                        _ = Marshal.FinalReleaseComObject(range);
                    }
                }
            }
            finally
            {
                _ = Marshal.FinalReleaseComObject(textPattern);
            }

            return;
        }

        string? name = element.CurrentName;
        if (!string.IsNullOrWhiteSpace(name))
        {
            _ = builder.AppendLine(name);
        }
    }

    private delegate bool EnumWindowsProc(nint hWnd, nint lParam);

    [DllImport("user32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, nint lParam);

    [DllImport("user32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool IsWindowVisible(nint hWnd);

    [DllImport("user32.dll", SetLastError = true)]
    private static extern uint GetWindowThreadProcessId(nint hWnd, out uint lpdwProcessId);

    [DllImport("user32.dll", EntryPoint = "GetWindowTextLengthW", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern int GetWindowTextLengthW(nint hWnd);

    [DllImport("user32.dll", EntryPoint = "GetWindowTextW", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern int GetWindowTextW(nint hWnd, char[] lpString, int nMaxCount);
}
