using Compuse.CuaDriver;

namespace Compuse.VerifyAfterAction.Tests;

/// <summary>
/// A scripted <see cref="IWindowsComputerDriver"/> for unit tests. Records the
/// action requests dispatched and serves scripted snapshots and action results;
/// unused surface throws <see cref="NotSupportedException"/>.
/// </summary>
internal sealed class ScriptedDriver : IWindowsComputerDriver
{
    private DriverActionResult _nextActionResult = new(
        DriverActionStatus.Succeeded,
        code: null,
        message: "ok",
        DriverDeliveryMode.Background,
        rawText: [],
        structuredJson: "{}");

    public ScriptedDriver()
    {
        InitializeBehavior = (_) => Task.FromResult(
            new McpInitializeResult("cua-driver", DriverVersion.Parse("0.27.0"), "2025-06-18", default));
    }

    public Func<CancellationToken, Task<McpInitializeResult>> InitializeBehavior { get; set; }

    public Func<WindowStateSnapshot>? WindowState { get; set; }

    public Func<Task<WindowStateSnapshot>>? WindowStateAsync { get; set; }

    public Func<uint?, bool, CancellationToken, Task<IReadOnlyList<WindowInfo>>>? ListWindowsBehavior { get; set; }

    public int GetWindowStateCalls { get; private set; }

    public int ListWindowsCalls { get; private set; }

    public List<object> Dispatched { get; } = [];

    public List<string> Calls { get; } = [];

    public void SetActionResult(DriverActionResult result) => _nextActionResult = result;

    public string ExecutablePath => "scripted";

    public string EffectivePermissionMode => "standard";

    public DriverVersion? Version => null;

    public bool IsReady => true;

    public Task<McpInitializeResult> InitializeAsync(CancellationToken cancellationToken) =>
        InitializeBehavior(cancellationToken);

    public string GetDiagnostics() => "scripted";

    public Task<DriverHealthReport> GetHealthAsync(CancellationToken cancellationToken) =>
        NotSupported<DriverHealthReport>();

    public Task<IReadOnlyList<ApplicationInfo>> ListApplicationsAsync(CancellationToken cancellationToken) =>
        NotSupported<IReadOnlyList<ApplicationInfo>>();

    public Task<IReadOnlyList<WindowInfo>> ListWindowsAsync(uint? pid = null, bool onScreenOnly = false, CancellationToken cancellationToken = default)
    {
        ListWindowsCalls++;
        cancellationToken.ThrowIfCancellationRequested();
        if (ListWindowsBehavior is not null)
        {
            return ListWindowsBehavior(pid, onScreenOnly, cancellationToken);
        }

        return Task.FromResult<IReadOnlyList<WindowInfo>>(
        [
            new WindowInfo(100, 42, appName: string.Empty, title: "target", new WindowBounds(0, 0, 400, 500), minimized: false, onScreen: true, zIndex: null)
        ]);
    }

    public async Task<WindowStateSnapshot> GetWindowStateAsync(
        uint pid,
        ulong windowId,
        WindowStateRequest? request = null,
        CancellationToken cancellationToken = default)
    {
        GetWindowStateCalls++;
        cancellationToken.ThrowIfCancellationRequested();
        if (WindowStateAsync is not null)
        {
            return await WindowStateAsync().ConfigureAwait(false);
        }

        return (WindowState ?? throw new InvalidOperationException("No window state is scripted."))();
    }

    public Task<LaunchResult> LaunchApplicationAsync(LaunchRequest request, CancellationToken cancellationToken) =>
        NotSupported<LaunchResult>();

    public Task<DriverActionResult> InvokeElementAsync(ElementTarget target, CancellationToken cancellationToken) =>
        Task.FromResult(Record("invoke_element", target));

    public Task<DriverActionResult> SetValueAsync(ElementTarget target, string value, CancellationToken cancellationToken)
    {
        _ = Record("set_value", new { target, value });
        return Task.FromResult(_nextActionResult);
    }

    public Task<DriverActionResult> TypeTextAsync(TypeTextRequest request, CancellationToken cancellationToken)
    {
        _ = Record("type_text", request);
        return Task.FromResult(_nextActionResult);
    }

    public Task<DriverActionResult> PressKeyAsync(KeyRequest request, CancellationToken cancellationToken)
    {
        _ = Record("press_key", request);
        return Task.FromResult(_nextActionResult);
    }

    public Task<DriverActionResult> HotkeyAsync(HotkeyRequest request, CancellationToken cancellationToken)
    {
        _ = Record("hotkey", request);
        return Task.FromResult(_nextActionResult);
    }

    public Task<DriverActionResult> ScrollAsync(ScrollRequest request, CancellationToken cancellationToken)
    {
        _ = Record("scroll", request);
        return Task.FromResult(_nextActionResult);
    }

    public Task<DriverActionResult> ClickAsync(ClickRequest request, CancellationToken cancellationToken)
    {
        _ = Record("click", request);
        return ClickOverride is not null
            ? ClickOverride(request, cancellationToken)
            : Task.FromResult(_nextActionResult);
    }

    public Func<ClickRequest, CancellationToken, Task<DriverActionResult>>? ClickOverride { get; set; }

    public Task<DriverActionResult> RightClickAsync(ClickRequest request, CancellationToken cancellationToken) =>
        NotSupported<DriverActionResult>();

    public Task<DriverActionResult> DoubleClickAsync(ClickRequest request, CancellationToken cancellationToken) =>
        NotSupported<DriverActionResult>();

    public Task<DriverActionResult> DragAsync(DragRequest request, CancellationToken cancellationToken) =>
        NotSupported<DriverActionResult>();

    public Task<ScreenCaptureInfo> CaptureWindowAsync(uint pid, ulong windowId, int? maxDimension = null, CancellationToken cancellationToken = default) =>
        NotSupported<ScreenCaptureInfo>();

    public Task<DriverActionResult> ClipboardWriteAsync(string text, CancellationToken cancellationToken) =>
        NotSupported<DriverActionResult>();

    public Task<string> ClipboardReadAsync(CancellationToken cancellationToken) =>
        NotSupported<string>();

    public Task<DriverActionResult> BringToFrontAsync(uint pid, ulong windowId, CancellationToken cancellationToken) =>
        NotSupported<DriverActionResult>();

    public Task<CursorPosition> GetCursorPositionAsync(CancellationToken cancellationToken) =>
        NotSupported<CursorPosition>();

    public Task<DesktopState> GetDesktopStateAsync(CancellationToken cancellationToken) =>
        NotSupported<DesktopState>();

    public Task<VerifyStateResult> VerifyStateAsync(VerifyRequest request, CancellationToken cancellationToken) =>
        NotSupported<VerifyStateResult>();

    public Task<BrowserPrepareResult> PrepareBrowserAsync(BrowserPrepareRequest request, CancellationToken cancellationToken) =>
        NotSupported<BrowserPrepareResult>();

    public Task<BrowserBinding> BindBrowserAsync(BrowserBindRequest request, CancellationToken cancellationToken) =>
        NotSupported<BrowserBinding>();

    public Task<BrowserSnapshot> SnapshotBrowserAsync(BrowserTabTarget target, bool includeScreenshot = false, string? query = null, CancellationToken cancellationToken = default) =>
        NotSupported<BrowserSnapshot>();

    public Task<DriverActionResult> NavigateBrowserAsync(BrowserNavigateRequest request, CancellationToken cancellationToken) =>
        NotSupported<DriverActionResult>();

    public Task<DriverActionResult> BrowserClickAsync(BrowserClickRequest request, CancellationToken cancellationToken) =>
        NotSupported<DriverActionResult>();

    public Task<DriverActionResult> BrowserTypeAsync(BrowserTypeRequest request, CancellationToken cancellationToken) =>
        NotSupported<DriverActionResult>();

    public Task<DriverActionResult> BrowserScrollAsync(BrowserScrollRequest request, CancellationToken cancellationToken) =>
        NotSupported<DriverActionResult>();

    public Task<DriverActionResult> BrowserSetInputFilesAsync(BrowserSetInputFilesRequest request, CancellationToken cancellationToken) =>
        NotSupported<DriverActionResult>();

    public Task<RecordingState> StartRecordingAsync(string outputDirectory, bool recordVideo = false, CancellationToken cancellationToken = default) =>
        NotSupported<RecordingState>();

    public Task<RecordingState> GetRecordingStateAsync(CancellationToken cancellationToken) =>
        NotSupported<RecordingState>();

    public Task<RecordingState> StopRecordingAsync(CancellationToken cancellationToken) =>
        NotSupported<RecordingState>();

    public Task StopAsync(CancellationToken cancellationToken) => Task.CompletedTask;

    public ValueTask DisposeAsync() => ValueTask.CompletedTask;

    private DriverActionResult Record(string call, object request)
    {
        Calls.Add(call);
        Dispatched.Add(request);
        return _nextActionResult;
    }

    private static Task<T> NotSupported<T>() =>
        Task.FromException<T>(new NotSupportedException("Not used by verify_after_action unit tests."));
}
