namespace Compuse.VerifyAfterAction.Tests;

/// <summary>
/// A scripted <see cref="IWindowIdentityProbe"/> for unit tests. The default
/// returns the same strong evidence on every probe so the identity checks pass
/// silently; tests override <see cref="Baseline"/>, <see cref="CurrentFactory"/>,
/// or <see cref="IsSameResult"/> to cover replacement, PID reuse,
/// inaccessible-process, and race cases deterministically.
/// </summary>
internal sealed class FakeIdentityProbe : IWindowIdentityProbe
{
    private static readonly DateTimeOffset StableCreated = new(2026, 1, 1, 0, 0, 0, TimeSpan.Zero);

    public WindowIdentityEvidence? Baseline { get; set; } = Evidence(processCreated: StableCreated, runtimeId: "1/2/3");

    public Func<int, WindowIdentityEvidence?>? CurrentFactory { get; set; }

    public bool? IsSameResult { get; set; }

    public int ProbeCalls { get; private set; }

    public Task<WindowIdentityEvidence?> ProbeAsync(uint pid, ulong windowId, CancellationToken cancellationToken)
    {
        cancellationToken.ThrowIfCancellationRequested();
        ProbeCalls++;
        if (ProbeCalls == 1)
        {
            return Task.FromResult(Baseline);
        }

        if (CurrentFactory is not null)
        {
            return Task.FromResult(CurrentFactory(ProbeCalls));
        }

        return Task.FromResult<WindowIdentityEvidence?>(Evidence(processCreated: StableCreated, runtimeId: "1/2/3"));
    }

    public bool? IsSameWindow(WindowIdentityEvidence baseline, WindowIdentityEvidence? current)
    {
        if (IsSameResult is not null)
        {
            return IsSameResult;
        }

        return WindowsWindowIdentityProbe.Instance.IsSameWindow(baseline, current);
    }

    internal static WindowIdentityEvidence Evidence(DateTimeOffset processCreated, string runtimeId) =>
        new(requestedPid: 42, windowId: 100, ownerPid: 42, processCreated, @"C:\app\app.exe", runtimeId);
}
