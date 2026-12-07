namespace Compuse.VerifyAfterAction;

/// <summary>
/// OS-level identity evidence captured for a top-level window. Each field is
/// best-effort: Windows may not expose every marker (elevated process, no UIA
/// provider, process already gone), and <see cref="StrongMarkerCount"/> records
/// how many durable, replacement-sensitive markers were actually captured.
/// PID/HWND alone is never "strong identity"; a fingerprint with no strong
/// markers cannot prove that a window has not been destroyed and recreated.
/// </summary>
public sealed record WindowIdentityEvidence
{
    public WindowIdentityEvidence(
        uint requestedPid,
        ulong windowId,
        uint? ownerPid,
        DateTimeOffset? processCreationTimeUtc,
        string? executablePath,
        string? uiaRuntimeIdKey)
    {
        RequestedPid = requestedPid;
        WindowId = windowId;
        OwnerPid = ownerPid;
        ProcessCreationTimeUtc = processCreationTimeUtc;
        ExecutablePath = executablePath;
        UiaRuntimeIdKey = uiaRuntimeIdKey;
    }

    public uint RequestedPid { get; }

    public ulong WindowId { get; }

    /// <summary>
    /// The process that currently owns the window handle, from
    /// <c>GetWindowThreadProcessId</c>. A value that differs from
    /// <see cref="RequestedPid"/> means the handle now belongs to a different
    /// process.
    /// </summary>
    public uint? OwnerPid { get; }

    /// <summary>
    /// The owning process's creation time. Two captures of the same process
    /// instance report the same time; a different time means the PID was reused
    /// by a different process instance.
    /// </summary>
    public DateTimeOffset? ProcessCreationTimeUtc { get; }

    /// <summary>
    /// The canonical executable path of the owning process
    /// (<c>QueryFullProcessImageName</c>). Case-insensitively compared.
    /// </summary>
    public string? ExecutablePath { get; }

    /// <summary>
    /// The top-level UI Automation runtime id chain joined into a stable key.
    /// This is a window-generation identity: a destroyed and recreated window,
    /// even with the same handle, receives a different runtime id while it
    /// lives.
    /// </summary>
    public string? UiaRuntimeIdKey { get; }

    /// <summary>
    /// How many durable, replacement-sensitive markers were captured: process
    /// creation time, executable path, and UIA runtime id.
    /// </summary>
    public int StrongMarkerCount =>
        (ProcessCreationTimeUtc is null ? 0 : 1)
        + (string.IsNullOrWhiteSpace(ExecutablePath) ? 0 : 1)
        + (string.IsNullOrWhiteSpace(UiaRuntimeIdKey) ? 0 : 1);
}

/// <summary>
/// A narrow, testable seam for capturing and revalidating Windows window
/// identity evidence. The production implementation reads Windows directly; unit
/// tests inject scripted implementations to cover replacement, PID reuse,
/// inaccessible-process, and race cases deterministically.
/// </summary>
public interface IWindowIdentityProbe
{
    /// <summary>
    /// Captures current identity evidence for the window, or <c>null</c> when no
    /// evidence is available (the handle is not a window, the process is
    /// inaccessible, or a probe source failed).
    /// </summary>
    public Task<WindowIdentityEvidence?> ProbeAsync(uint pid, ulong windowId, CancellationToken cancellationToken);

    /// <summary>
    /// Compares a baseline capture against a current capture (or <c>null</c>
    /// when the window is no longer observable). Returns <c>true</c> when the
    /// two observations belong to the same window, <c>false</c> when Windows
    /// exposes evidence of replacement or the baseline identity is no longer
    /// observable, and <c>null</c> when the baseline carries no strong markers
    /// so no determination can be made. Title and bounds are never compared: a
    /// legitimate title or bounds change must not look like replacement.
    /// </summary>
    public bool? IsSameWindow(WindowIdentityEvidence baseline, WindowIdentityEvidence? current);
}
