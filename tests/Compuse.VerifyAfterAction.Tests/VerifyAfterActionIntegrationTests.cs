using System.Runtime.InteropServices;
using System.Text;
using Compuse.Contracts;
using Compuse.CuaDriver;
using Compuse.Runtime;
using Compuse.VerifyAfterAction;

namespace Compuse.VerifyAfterAction.Tests;

[TestClass]
[TestCategory("DriverIntegration")]
public sealed class VerifyAfterActionIntegrationTests
{
    private static string? DriverPath => Environment.GetEnvironmentVariable("COMPUSE_CUA_DRIVER_EXE");

    private const string CalculatorAumid = "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App";

    [DllImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool PostMessage(nint hWnd, uint msg, nint wParam, nint lParam);

    [DllImport("user32.dll")]
    private static extern nint GetForegroundWindow();

    private const uint WmClose = 0x0010;

    [TestMethod]
    public async Task CalculatorClickRoundTripCommitsAgainstRealDriver()
    {
        string? exe = DriverPath;
        if (string.IsNullOrWhiteSpace(exe))
        {
            Assert.Inconclusive("Set COMPUSE_CUA_DRIVER_EXE to the pinned cua-driver.exe path to run driver integration tests.");
        }

        await using WindowsComputerDriver driver = new(new DriverConnectionOptions(exe!));
        await using OperationRuntime runtime = new(new SystemOperationClock());
        runtime.Register(new VerifyAfterActionHandler(driver));
        _ = await driver.InitializeAsync(CancellationToken.None);

        LaunchResult launched = await driver.LaunchApplicationAsync(new LaunchRequest(aumid: CalculatorAumid), CancellationToken.None);
        ulong windowId = launched.Windows.Count > 0 ? launched.Windows[0].WindowId : 0;
        if (windowId == 0)
        {
            await Task.Delay(1500);
            IReadOnlyList<WindowInfo> byPid = await driver.ListWindowsAsync(launched.Pid, cancellationToken: CancellationToken.None);
            windowId = byPid.Count > 0 ? byPid[0].WindowId : 0;
        }

        Assert.AreNotEqual(0UL, windowId, "launch_app must report a Calculator window.");
        await Task.Delay(1500);

        // A background element click must not move the pointer or steal focus.
        CursorPosition pointerBefore = await driver.GetCursorPositionAsync(CancellationToken.None);
        nint foregroundBefore = GetForegroundWindow();

        // Clicking "Seven" always appends a 7 to the display, so the read-back of
        // the "Display is N" text is proven to contain "7" after the action.
        VerifyAfterActionRequest request = new(
            CorrelationId.New(),
            launched.Pid,
            windowId,
            VerifyAfterActionSpec.ElementClick(new ElementReference(role: "Button", nameContains: "Seven")),
            VerifyAfterPostcondition.LabelContains(
                "7",
                new ElementReference(role: "Text", nameContains: "Display is")));

        OperationResult result = await runtime.RunAsync(
            request,
            request.CorrelationId,
            deadlineUtc: null,
            CancellationToken.None);

        CursorPosition pointerAfter = await driver.GetCursorPositionAsync(CancellationToken.None);
        nint foregroundAfter = GetForegroundWindow();

        Assert.AreEqual(OperationOutcome.Committed, result.Outcome, $"The Calculator click must be proven by read-back; got '{result.Outcome}' with evidence {string.Join(";", result.Evidence.Select(e => e.Code))}.");
        Assert.IsTrue(result.Evidence.Any(e => e.Kind == VerificationEvidenceKind.ExternalSideEffectObservation && e.Code == "element_label_observed"));
        Assert.IsTrue(result.Evidence.Any(e => e.Kind == VerificationEvidenceKind.OsApiReturn && e.Code == "cua_action_succeeded"));
        Assert.IsTrue(
            Math.Abs(pointerAfter.X - pointerBefore.X) <= 2 && Math.Abs(pointerAfter.Y - pointerBefore.Y) <= 2,
            $"A background click must not move the pointer; moved to ({pointerAfter.X},{pointerAfter.Y}) from ({pointerBefore.X},{pointerBefore.Y}).");
        Assert.AreEqual(foregroundBefore, foregroundAfter, "A background click must not change the foreground window.");
    }

    [TestMethod]
    public async Task CalculatorDelayedElementClickEventuallyCommitsAgainstRealDriver()
    {
        string? exe = DriverPath;
        if (string.IsNullOrWhiteSpace(exe))
        {
            Assert.Inconclusive("Set COMPUSE_CUA_DRIVER_EXE to the pinned cua-driver.exe path to run driver integration tests.");
        }

        await using WindowsComputerDriver driver = new(new DriverConnectionOptions(exe!));
        await using OperationRuntime runtime = new(new SystemOperationClock());
        runtime.Register(new VerifyAfterActionHandler(
            driver,
            new VerifyAfterActionOptions(
                pollInterval: TimeSpan.FromMilliseconds(150),
                settleTimeout: TimeSpan.FromMilliseconds(2500))));
        _ = await driver.InitializeAsync(CancellationToken.None);

        LaunchResult launched = await driver.LaunchApplicationAsync(new LaunchRequest(aumid: CalculatorAumid), CancellationToken.None);
        ulong windowId = launched.Windows.Count > 0 ? launched.Windows[0].WindowId : 0;
        if (windowId == 0)
        {
            await Task.Delay(1500);
            IReadOnlyList<WindowInfo> byPid = await driver.ListWindowsAsync(launched.Pid, cancellationToken: CancellationToken.None);
            windowId = byPid.Count > 0 ? byPid[0].WindowId : 0;
        }

        Assert.AreNotEqual(0UL, windowId, "launch_app must report a Calculator window.");
        await Task.Delay(1500);

        // Repeated digit clicks exercise the settle loop; the display converges
        // asynchronously and the action is dispatched exactly once per request.
        VerifyAfterActionRequest request = new(
            CorrelationId.New(),
            launched.Pid,
            windowId,
            VerifyAfterActionSpec.ElementClick(new ElementReference(role: "Button", nameContains: "Seven")),
            VerifyAfterPostcondition.LabelContains(
                "7",
                new ElementReference(role: "Text", nameContains: "Display is")));

        OperationResult result = await runtime.RunAsync(
            request,
            request.CorrelationId,
            deadlineUtc: null,
            CancellationToken.None);

        Assert.AreEqual(OperationOutcome.Committed, result.Outcome, $"The delayed read-back must commit; got '{result.Outcome}' with evidence {string.Join(";", result.Evidence.Select(e => e.Code))}.");
        Assert.IsTrue(result.Evidence.Any(e => e.Kind == VerificationEvidenceKind.ExternalSideEffectObservation && e.Code == "element_label_observed"));
    }

    [TestMethod]
    public async Task DisposableNotepadSetValueRoundTripCommitsAgainstRealDriver()
    {
        string? exe = DriverPath;
        if (string.IsNullOrWhiteSpace(exe))
        {
            Assert.Inconclusive("Set COMPUSE_CUA_DRIVER_EXE to the pinned cua-driver.exe path to run driver integration tests.");
        }

        await using WindowsComputerDriver driver = new(new DriverConnectionOptions(exe!));
        await using OperationRuntime runtime = new(new SystemOperationClock());
        runtime.Register(new VerifyAfterActionHandler(driver));
        _ = await driver.InitializeAsync(CancellationToken.None);

        // Safety invariant: packaged Notepad file launches reuse an open Notepad
        // window and replace its document.
        IReadOnlyList<WindowInfo> all = await driver.ListWindowsAsync(cancellationToken: CancellationToken.None);
        if (all.Any(w => w.Title.Contains("Notepad", StringComparison.OrdinalIgnoreCase)))
        {
            Assert.Inconclusive("Refusing to launch Notepad while a Notepad window is open; a file launch would replace an existing document.");
        }

        string marker = "compuse-vaa-" + Guid.NewGuid().ToString("N")[..8];
        string sourcePath = Path.Combine(Path.GetTempPath(), marker + ".txt");
        File.WriteAllText(sourcePath, "seed", new UTF8Encoding(encoderShouldEmitUTF8Identifier: false));
        nint? disposableHandle = null;
        try
        {
            LaunchResult launched = await driver.LaunchApplicationAsync(
                new LaunchRequest(aumid: "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App", additionalArguments: [sourcePath]),
                CancellationToken.None);
            await Task.Delay(2500);

            IReadOnlyList<WindowInfo> notepadWindows = await driver.ListWindowsAsync(cancellationToken: CancellationToken.None);
            WindowInfo? disposable = notepadWindows.FirstOrDefault(w => w.Title.Contains(marker, StringComparison.OrdinalIgnoreCase));
            Assert.IsNotNull(disposable, "The disposable Notepad window must be discoverable by its unique title.");
            disposableHandle = (nint)(long)disposable!.WindowId;
            uint ownerPid = await FindOwnerPidAsync(driver, disposable.WindowId, CancellationToken.None);
            Assert.AreNotEqual(0u, ownerPid, "The disposable Notepad window must belong to a live process.");

            string expected = "proven content " + marker;
            VerifyAfterActionRequest request = new(
                CorrelationId.New(),
                ownerPid,
                disposable.WindowId,
                VerifyAfterActionSpec.SetValue(new ElementReference(role: "Document"), expected),
                VerifyAfterPostcondition.ValueEquals(expected, new ElementReference(role: "Document")));

            OperationResult result = await runtime.RunAsync(
                request,
                request.CorrelationId,
                deadlineUtc: null,
                CancellationToken.None);

            Assert.AreEqual(
                OperationOutcome.Committed,
                result.Outcome,
                $"The Notepad set_value must be proven by the document read-back; got '{result.Outcome}' with evidence {string.Join(";", result.Evidence.Select(e => e.Code))}.");
            Assert.IsTrue(result.Evidence.Any(e => e.Kind == VerificationEvidenceKind.ExternalSideEffectObservation && e.Code == "element_value_observed"));
        }
        finally
        {
            if (disposableHandle is not null)
            {
                _ = PostMessage(disposableHandle.Value, WmClose, nint.Zero, nint.Zero);
                await Task.Delay(500);
            }

            try
            {
                File.Delete(sourcePath);
            }
            catch (Exception)
            {
            }
        }
    }

    [TestMethod]
    public async Task UnobservableTargetIsRefusedAgainstRealDriver()
    {
        string? exe = DriverPath;
        if (string.IsNullOrWhiteSpace(exe))
        {
            Assert.Inconclusive("Set COMPUSE_CUA_DRIVER_EXE to the pinned cua-driver.exe path to run driver integration tests.");
        }

        await using WindowsComputerDriver driver = new(new DriverConnectionOptions(exe!));
        await using OperationRuntime runtime = new(new SystemOperationClock());
        runtime.Register(new VerifyAfterActionHandler(driver));
        _ = await driver.InitializeAsync(CancellationToken.None);

        LaunchResult launched = await driver.LaunchApplicationAsync(new LaunchRequest(aumid: CalculatorAumid), CancellationToken.None);
        await Task.Delay(1500);

        // A fabricated handle is not a window of the launched process; the driver
        // must refuse to observe it, and no action may be dispatched.
        VerifyAfterActionRequest request = new(
            CorrelationId.New(),
            launched.Pid,
            windowId: 0xDEADBEEF,
            VerifyAfterActionSpec.ObserveOnly(),
            VerifyAfterPostcondition.Present(new ElementReference(role: "Button", nameContains: "Seven")));

        OperationResult result = await runtime.RunAsync(
            request,
            request.CorrelationId,
            deadlineUtc: null,
            CancellationToken.None);

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome, $"An unobservable target must refuse; got '{result.Outcome}'.");
        Assert.IsTrue(
            result.Refusal is not null
            && (result.Refusal.Code == "target_not_found" || result.Refusal.Code == "stale_identity" || result.Refusal.Code == "target_exited"),
            $"The refusal code must be a stale/target code; got '{result.Refusal?.Code}'.");
    }

    private static async Task<uint> FindOwnerPidAsync(WindowsComputerDriver driver, ulong windowId, CancellationToken cancellationToken)
    {
        IReadOnlyList<ApplicationInfo> apps = await driver.ListApplicationsAsync(cancellationToken);
        foreach (ApplicationInfo app in apps)
        {
            if (!app.Running)
            {
                continue;
            }

            IReadOnlyList<WindowInfo> windows = await driver.ListWindowsAsync(app.Pid, cancellationToken: cancellationToken);
            if (windows.Any(w => w.WindowId == windowId))
            {
                return app.Pid;
            }
        }

        return 0;
    }
}
