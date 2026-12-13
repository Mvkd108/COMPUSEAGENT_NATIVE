using System.Diagnostics;
using System.Runtime.InteropServices;
using Interop.UIAutomationClient;

namespace Compuse.Observer;

public enum ObserverEventKind
{
    FocusChanged = 1,
    TextChanged = 2,
    WindowOpened = 3
}

public sealed record ObservedUiEvent(
    ObserverEventKind Kind,
    uint Pid,
    ulong WindowId,
    string ProcessName,
    string WindowTitle,
    string RedactedText,
    DateTimeOffset ObservedAtUtc,
    bool IsUntrustedScreenData = true);

public interface IUiEventObserver : IDisposable
{
    public bool IsRunning { get; }

    public void StartObserving(ObserverPolicy policy, Action<ObservedUiEvent> onEvent);

    public void UpdatePolicy(ObserverPolicy policy);

    public void StopObserving();
}

public sealed class WindowsUiaEventObserver : IUiEventObserver
{
    private const int MaxCapturedChars = 2048;

    private readonly Lock _gate = new();
    private readonly ITimelineStore? _timelineStore;
    private readonly WindowTextDiffer _differ = new();
    private CUIAutomation? _uia;
    private IUIAutomationElement? _rootElement;
    private FocusHandler? _focusHandler;
    private AutomationHandler? _windowOpenedHandler;
    private volatile ObserverPolicy _policy = new(isEnabled: false);
    private Action<ObservedUiEvent>? _onEvent;
    private bool _running;
    private bool _disposed;

    public WindowsUiaEventObserver(ITimelineStore? timelineStore = null)
    {
        _timelineStore = timelineStore;
    }

    public bool IsRunning
    {
        get
        {
            lock (_gate)
            {
                return _running;
            }
        }
    }

    public void StartObserving(ObserverPolicy policy, Action<ObservedUiEvent> onEvent)
    {
        ArgumentNullException.ThrowIfNull(policy);
        ArgumentNullException.ThrowIfNull(onEvent);

        lock (_gate)
        {
            ObjectDisposedException.ThrowIf(_disposed, this);
            _policy = policy;
            _onEvent = onEvent;

            if (!policy.IsEnabled || _running)
            {
                return;
            }

            CUIAutomation uia = new();
            IUIAutomationElement root = uia.GetRootElement();
            FocusHandler focusHandler = new(this);
            AutomationHandler? windowOpenedHandler = new(this, ObserverEventKind.WindowOpened);

            try
            {
                uia.AddFocusChangedEventHandler(null, focusHandler);
            }
            catch (Exception)
            {
                _ = Marshal.FinalReleaseComObject(root);
                _ = Marshal.FinalReleaseComObject(uia);
                throw;
            }

            try
            {
                uia.AddAutomationEventHandler(UIA_EventIds.UIA_Window_WindowOpenedEventId, root, TreeScope.TreeScope_Subtree, null, windowOpenedHandler);
            }
            catch (COMException)
            {
                windowOpenedHandler = null;
            }

            _uia = uia;
            _rootElement = root;
            _focusHandler = focusHandler;
            _windowOpenedHandler = windowOpenedHandler;
            _running = true;
        }
    }

    public void UpdatePolicy(ObserverPolicy policy)
    {
        ArgumentNullException.ThrowIfNull(policy);
        _policy = policy;
    }

    public void StopObserving()
    {
        lock (_gate)
        {
            if (!_running)
            {
                return;
            }

            _running = false;
            try
            {
                if (_uia is not null && _focusHandler is not null)
                {
                    _uia.RemoveFocusChangedEventHandler(_focusHandler);
                }

                if (_uia is not null && _rootElement is not null && _windowOpenedHandler is not null)
                {
                    _uia.RemoveAutomationEventHandler(UIA_EventIds.UIA_Window_WindowOpenedEventId, _rootElement, _windowOpenedHandler);
                }
            }
            catch (Exception)
            {
            }
            finally
            {
                if (_rootElement is not null)
                {
                    _ = Marshal.FinalReleaseComObject(_rootElement);
                    _rootElement = null;
                }

                if (_uia is not null)
                {
                    _ = Marshal.FinalReleaseComObject(_uia);
                    _uia = null;
                }

                _focusHandler = null;
                _windowOpenedHandler = null;
            }
        }
    }

    public void Dispose()
    {
        lock (_gate)
        {
            if (_disposed)
            {
                return;
            }

            _disposed = true;
        }

        StopObserving();
    }

    private void HandleElementEvent(ObserverEventKind kind, IUIAutomationElement? sender)
    {
        if (sender is null)
        {
            return;
        }

        ObserverPolicy currentPolicy = _policy;
        if (!currentPolicy.IsEnabled || currentPolicy.IsPaused)
        {
            return;
        }

        try
        {
            if (sender.CurrentIsPassword != 0)
            {
                return;
            }

            int rawPid = sender.CurrentProcessId;
            if (rawPid <= 0)
            {
                return;
            }

            uint pid = checked((uint)rawPid);
            string? processName = TryGetProcessName(pid);
            if (!currentPolicy.IsProcessObserved(processName))
            {
                return;
            }

            nint hwnd = sender.CurrentNativeWindowHandle;
            string rawTitle = sender.CurrentName ?? string.Empty;
            string rawText = TryReadElementText(sender);

            string safeTitle = TextRedactor.Redact(rawTitle).RedactedText;
            string safeText = TextRedactor.Redact(rawText).RedactedText;
            string deltaText = _differ.ComputeDelta(pid, unchecked((ulong)hwnd), safeText);
            if (string.IsNullOrWhiteSpace(deltaText))
            {
                return;
            }

            DateTimeOffset now = DateTimeOffset.UtcNow;

            ObservedUiEvent observed = new(
                kind,
                pid,
                unchecked((ulong)hwnd),
                processName!,
                safeTitle,
                deltaText,
                now,
                IsUntrustedScreenData: true);

            _timelineStore?.Append(new TimelineEntry(
                Guid.NewGuid(),
                now,
                processName!,
                safeTitle,
                Workstream: null,
                deltaText,
                IsUntrustedScreenData: true));

            _onEvent?.Invoke(observed);
        }
        catch (Exception)
        {
        }
    }

    private static string TryReadElementText(IUIAutomationElement element)
    {
        try
        {
            if (element.GetCurrentPattern(UIA_PatternIds.UIA_TextPatternId) is IUIAutomationTextPattern textPattern)
            {
                try
                {
                    IUIAutomationTextRange? range = textPattern.DocumentRange;
                    if (range is not null)
                    {
                        try
                        {
                            string text = range.GetText(MaxCapturedChars) ?? string.Empty;
                            return text.Length > MaxCapturedChars ? text[^MaxCapturedChars..] : text;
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
            }

            return element.CurrentName ?? string.Empty;
        }
        catch (Exception)
        {
            return string.Empty;
        }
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

    private sealed class FocusHandler : IUIAutomationFocusChangedEventHandler
    {
        private readonly WindowsUiaEventObserver _owner;

        public FocusHandler(WindowsUiaEventObserver owner)
        {
            _owner = owner;
        }

        public void HandleFocusChangedEvent(IUIAutomationElement sender) =>
            _owner.HandleElementEvent(ObserverEventKind.FocusChanged, sender);
    }

    private sealed class AutomationHandler : IUIAutomationEventHandler
    {
        private readonly WindowsUiaEventObserver _owner;
        private readonly ObserverEventKind _kind;

        public AutomationHandler(WindowsUiaEventObserver owner, ObserverEventKind kind)
        {
            _owner = owner;
            _kind = kind;
        }

        public void HandleAutomationEvent(IUIAutomationElement sender, int eventId) =>
            _owner.HandleElementEvent(_kind, sender);
    }
}
