using System.Runtime.InteropServices;

namespace Compuse.VerifyAfterAction.Tests;

[TestClass]
public sealed class WindowsWindowIdentityProbeTests
{
    private const uint WsPopup = 0x80000000;

    [TestMethod]
    public async Task ProbeAsyncReadsUnicodeExecutablePathAndTracksWindowLifecycle()
    {
        nint hwnd = CreateWindowExW(
            dwExStyle: 0,
            lpClassName: "STATIC",
            lpWindowName: "CompuseIdentityProbeTest",
            dwStyle: WsPopup,
            x: 0,
            y: 0,
            nWidth: 1,
            nHeight: 1,
            hWndParent: nint.Zero,
            hMenu: nint.Zero,
            hInstance: nint.Zero,
            lpParam: nint.Zero);

        Assert.AreNotEqual(nint.Zero, hwnd, $"CreateWindowExW failed with Win32 error {Marshal.GetLastWin32Error()}.");

        uint currentPid = checked((uint)Environment.ProcessId);
        ulong windowId = unchecked((ulong)hwnd);
        WindowIdentityEvidence? first;

        try
        {
            first = await WindowsWindowIdentityProbe.Instance.ProbeAsync(currentPid, windowId, CancellationToken.None);
            Assert.IsNotNull(first);
            Assert.AreEqual(currentPid, first.OwnerPid);
            Assert.IsNotNull(first.ProcessCreationTimeUtc);
            Assert.IsFalse(string.IsNullOrWhiteSpace(first.ExecutablePath));
            Assert.IsTrue(
                string.Equals(Environment.ProcessPath, first.ExecutablePath, StringComparison.OrdinalIgnoreCase),
                $"Expected ExecutablePath '{Environment.ProcessPath}', got '{first.ExecutablePath}'.");
            Assert.IsTrue(first.StrongMarkerCount >= 2);

            WindowIdentityEvidence? second = await WindowsWindowIdentityProbe.Instance.ProbeAsync(currentPid, windowId, CancellationToken.None);
            Assert.IsNotNull(second);
            Assert.AreEqual(true, WindowsWindowIdentityProbe.Instance.IsSameWindow(first, second));
        }
        finally
        {
            _ = DestroyWindow(hwnd);
        }

        WindowIdentityEvidence? afterDestroy = await WindowsWindowIdentityProbe.Instance.ProbeAsync(currentPid, windowId, CancellationToken.None);
        Assert.IsNull(afterDestroy);
        Assert.AreEqual(false, WindowsWindowIdentityProbe.Instance.IsSameWindow(first, afterDestroy));
    }

    [TestMethod]
    public async Task ProbeAsyncReturnsNullForZeroHandle()
    {
        WindowIdentityEvidence? evidence = await WindowsWindowIdentityProbe.Instance.ProbeAsync(
            checked((uint)Environment.ProcessId),
            windowId: 0,
            CancellationToken.None);

        Assert.IsNull(evidence);
    }

    [DllImport("user32.dll", EntryPoint = "CreateWindowExW", CharSet = CharSet.Unicode, SetLastError = true)]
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
}
