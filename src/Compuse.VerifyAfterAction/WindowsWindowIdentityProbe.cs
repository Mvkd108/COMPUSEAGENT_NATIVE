using System.Globalization;
using System.Runtime.InteropServices;
using Interop.UIAutomationClient;

namespace Compuse.VerifyAfterAction;

/// <summary>
/// Captures and revalidates window identity directly from Windows: HWND→PID
/// ownership, process creation time, the canonical executable path, and the
/// top-level UI Automation runtime id. Every source is best-effort; failures are
/// recorded as absent markers, never thrown, so a probe never faults the
/// operation. This is "as strong as Windows exposes": when no strong marker is
/// available the caller must not describe the identity as strong.
/// </summary>
public sealed partial class WindowsWindowIdentityProbe : IWindowIdentityProbe
{
    private const uint ProcessQueryLimitedInformation = 0x1000;

    public static readonly WindowsWindowIdentityProbe Instance = new();

    public Task<WindowIdentityEvidence?> ProbeAsync(
        uint pid,
        ulong windowId,
        CancellationToken cancellationToken)
    {
        cancellationToken.ThrowIfCancellationRequested();

        nint hwnd = (nint)windowId;
        uint threadId = GetWindowThreadProcessId(hwnd, out uint ownerPid);
        if (threadId == 0 || ownerPid == 0)
        {
            // The handle is not currently a top-level window owned by a process.
            return Task.FromResult<WindowIdentityEvidence?>(null);
        }

        DateTimeOffset? creationTime;
        string? executablePath;
        TryReadProcessIdentity(ownerPid, out creationTime, out executablePath);

        string? uiaRuntimeIdKey = TryReadUiaRuntimeIdKey(hwnd);

        return Task.FromResult<WindowIdentityEvidence?>(
            new WindowIdentityEvidence(pid, windowId, ownerPid, creationTime, executablePath, uiaRuntimeIdKey));
    }

    public bool? IsSameWindow(WindowIdentityEvidence baseline, WindowIdentityEvidence? current)
    {
        ArgumentNullException.ThrowIfNull(baseline);

        if (baseline.StrongMarkerCount == 0)
        {
            return null;
        }

        if (current is null || current.StrongMarkerCount == 0)
        {
            // Previously observable identity is no longer observable: fail
            // closed rather than claiming the window is unchanged.
            return false;
        }

        if (baseline.OwnerPid != current.OwnerPid)
        {
            return false;
        }

        if (baseline.ProcessCreationTimeUtc is DateTimeOffset baselineCreated)
        {
            if (current.ProcessCreationTimeUtc is not DateTimeOffset currentCreated
                || baselineCreated != currentCreated)
            {
                return false;
            }
        }

        if (!string.IsNullOrWhiteSpace(baseline.ExecutablePath))
        {
            if (string.IsNullOrWhiteSpace(current.ExecutablePath)
                || !string.Equals(baseline.ExecutablePath, current.ExecutablePath, StringComparison.OrdinalIgnoreCase))
            {
                return false;
            }
        }

        if (!string.IsNullOrWhiteSpace(baseline.UiaRuntimeIdKey))
        {
            if (string.IsNullOrWhiteSpace(current.UiaRuntimeIdKey)
                || !string.Equals(baseline.UiaRuntimeIdKey, current.UiaRuntimeIdKey, StringComparison.Ordinal))
            {
                return false;
            }
        }

        return true;
    }

    private static void TryReadProcessIdentity(
        uint processId,
        out DateTimeOffset? creationTime,
        out string? executablePath)
    {
        creationTime = null;
        executablePath = null;

        nint process = OpenProcess(ProcessQueryLimitedInformation, bInheritHandle: false, processId);
        if (process == nint.Zero)
        {
            return;
        }

        try
        {
            if (GetProcessTimes(process, out long created, out _, out _, out _))
            {
                creationTime = DateTimeOffset.FromFileTime(created);
            }

            executablePath = ReadProcessImageName(process);
        }
        finally
        {
            _ = CloseHandle(process);
        }
    }

    private static string? ReadProcessImageName(nint process)
    {
        uint size = 4096;
        char[] buffer = new char[4096];
        if (QueryFullProcessImageName(process, 0, buffer, ref size))
        {
            return new string(buffer, 0, (int)size);
        }

        return null;
    }

    private static string? TryReadUiaRuntimeIdKey(nint hwnd)
    {
        try
        {
            CUIAutomation uia = new();
            IUIAutomationElement? element = null;
            try
            {
                element = uia.ElementFromHandle(hwnd);
                if (element is null)
                {
                    return null;
                }

                int[]? runtimeId = element.GetRuntimeId();
                if (runtimeId is null || runtimeId.Length == 0)
                {
                    return null;
                }

                return string.Join(
                    "/",
                    runtimeId.Select(value => value.ToString(CultureInfo.InvariantCulture)));
            }
            finally
            {
                if (element is not null)
                {
                    _ = Marshal.FinalReleaseComObject(element);
                }

                _ = Marshal.FinalReleaseComObject(uia);
            }
        }
        catch (Exception)
        {
            // No UIA provider, elevated window, or stale handle: the runtime-id
            // marker is simply unavailable for this observation.
            return null;
        }
    }

    [LibraryImport("user32.dll", SetLastError = true)]
    private static partial uint GetWindowThreadProcessId(nint hWnd, out uint lpdwProcessId);

    [LibraryImport("kernel32.dll", SetLastError = true)]
    private static partial nint OpenProcess(uint dwDesiredAccess, [MarshalAs(UnmanagedType.Bool)] bool bInheritHandle, uint dwProcessId);

    [LibraryImport("kernel32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool CloseHandle(nint hObject);

    [LibraryImport("kernel32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool GetProcessTimes(
        nint hProcess,
        out long lpCreationTime,
        out long lpExitTime,
        out long lpKernelTime,
        out long lpUserTime);

    [DllImport("kernel32.dll", EntryPoint = "QueryFullProcessImageNameW", CharSet = CharSet.Unicode, SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool QueryFullProcessImageName(
        nint hProcess,
        uint dwFlags,
        char[] lpExeName,
        ref uint lpdwSize);
}
