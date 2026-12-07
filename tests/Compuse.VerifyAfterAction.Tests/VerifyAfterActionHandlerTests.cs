using Compuse.Contracts;
using Compuse.CuaDriver;
using Compuse.Runtime;

namespace Compuse.VerifyAfterAction.Tests;

[TestClass]
public sealed class VerifyAfterActionHandlerTests
{
    private static readonly ElementReference SevenButton =
        new(role: "Button", nameContains: "Seven");

    private static readonly ElementReference DisplayText =
        new(role: "Text", nameContains: "Display is");

    private static readonly ScreenCaptureInfo CalculatorShot =
        new(pngData: null, "image/png", width: 400, height: 500);

    private static WindowStateSnapshot Calculator(string displayLabel, string snapshotId)
    {
        return new WindowStateSnapshot(
            pid: 42,
            windowId: 100,
            "Calculator",
            "Calculator",
            new WindowBounds(0, 0, 400, 500),
            new[]
            {
                new AccessibilityElementInfo(8, "Text", displayLabel, value: null, enabled: true, selected: false, [], new WindowBounds(59, 130, 400, 94), parentIndex: null, depth: 2, $"{snapshotId}:8"),
                new AccessibilityElementInfo(26, "Button", "Seven", value: null, enabled: true, selected: false, ["invoke"], new WindowBounds(300, 400, 60, 50), parentIndex: null, depth: 3, $"{snapshotId}:26")
            },
            treeMarkdown: "- Window",
            totalElementCount: 2,
            screenshot: CalculatorShot,
            captureCoverage: null,
            snapshotId);
    }

    private static VerifyAfterActionRequest ElementClickRequest(
        DriverDeliveryMode deliveryMode = DriverDeliveryMode.Background,
        VerifyAfterPostcondition? postcondition = null)
    {
        return new VerifyAfterActionRequest(
            CorrelationId.New(),
            pid: 42,
            windowId: 100,
            VerifyAfterActionSpec.ElementClick(SevenButton),
            postcondition ?? VerifyAfterPostcondition.LabelContains("Display is 7", DisplayText),
            deadlineUtc: null,
            deliveryMode);
    }

    private static Task<OperationResult> RunAsync(ScriptedDriver driver, VerifyAfterActionRequest request) =>
        RunAsync(driver, request, CancellationToken.None);

    private static Task<OperationResult> RunAsync(
        ScriptedDriver driver,
        VerifyAfterActionRequest request,
        CancellationToken cancellationToken) =>
        RunAsync(driver, request, probe: null, cancellationToken);

    private static async Task<OperationResult> RunAsync(
        ScriptedDriver driver,
        VerifyAfterActionRequest request,
        IWindowIdentityProbe? probe,
        CancellationToken cancellationToken)
    {
        await using OperationRuntime runtime = new(new SystemOperationClock());
        runtime.Register(new VerifyAfterActionHandler(
            driver,
            new VerifyAfterActionOptions(
                pollInterval: TimeSpan.FromMilliseconds(20),
                settleTimeout: TimeSpan.FromMilliseconds(60)),
            probe ?? new FakeIdentityProbe()));
        return await runtime.RunAsync(request, request.CorrelationId, request.DeadlineUtc, cancellationToken);
    }

    private static async Task<OperationResult> RunWithSettleAsync(
        ScriptedDriver driver,
        VerifyAfterActionRequest request,
        TimeSpan settleTimeout,
        IOperationClock? clock = null,
        IWindowIdentityProbe? probe = null)
    {
        await using OperationRuntime runtime = new(clock ?? new SystemOperationClock());
        runtime.Register(new VerifyAfterActionHandler(
            driver,
            new VerifyAfterActionOptions(
                pollInterval: TimeSpan.FromMilliseconds(20),
                settleTimeout),
            probe ?? new FakeIdentityProbe()));
        return await runtime.RunAsync(request, request.CorrelationId, request.DeadlineUtc, CancellationToken.None);
    }

    /// <summary>
    /// Scripts a sequence of window states by call index (first call = pre-action
    /// snapshot, subsequent calls = post-action observations).
    /// </summary>
    private static Func<Task<WindowStateSnapshot>> Sequence(
        params Func<WindowStateSnapshot>[] snapshots)
    {
        int index = 0;
        return () =>
        {
            Func<WindowStateSnapshot> next = snapshots[index];
            index = Math.Min(index + 1, snapshots.Length - 1);
            return Task.FromResult(next());
        };
    }

    private static DriverActionResult Success() =>
        new(DriverActionStatus.Succeeded, code: null, "ok", DriverDeliveryMode.Background, [], """{"delivery":{"mode":"background"},"route":"accessibility","effect":"unverifiable"}""");

    private static DriverActionResult Refusal(string code, string message = "refused by driver") =>
        new(DriverActionStatus.Refused, code, message, DriverDeliveryMode.Background, [], """{"effect":"refused"}""");

    // ---------------------------------------------------------------- committed

    [TestMethod]
    public async Task CommittedOnlyWhenReadBackProvesThePostcondition()
    {
        ScriptedDriver driver = new()
        {
            WindowStateAsync = Sequence(
                () => Calculator("Display is 0", "s00000001"),
                () => Calculator("Display is 7", "s00000002"))
        };
        driver.SetActionResult(Success());

        OperationResult result = await RunAsync(driver, ElementClickRequest());

        Assert.AreEqual(OperationOutcome.Committed, result.Outcome);
        Assert.IsTrue(result.Evidence.Any(e => e.Kind == VerificationEvidenceKind.ExternalSideEffectObservation && e.Code == "element_label_observed"));
        Assert.AreEqual(2, driver.GetWindowStateCalls);
        Assert.AreEqual("click", driver.Calls.Single());
        ClickRequest dispatched = (ClickRequest)driver.Dispatched.Single();
        Assert.AreEqual(DriverDeliveryMode.Background, dispatched.DeliveryMode);
        Assert.AreEqual("s00000001:26", dispatched.ElementTarget!.ElementToken, "The action must dispatch with the token minted by the handler's own snapshot.");
    }

    [TestMethod]
    public async Task SetValueCommitsOnValueReadBack()
    {
        // The first snapshot carries the edit element; the read-back exposes the
        // expected value after the action.
        WindowStateSnapshot EditSnapshot()
        {
            AccessibilityElementInfo edit = new(8, "Edit", "notepad", value: "expected value", enabled: true, selected: false, ["set_value"], null, null, 2, "s00000002:8");
            return new WindowStateSnapshot(42, 100, "Notepad", "Notepad", null, [edit], null, 1, null, null, "s00000002");
        }

        ScriptedDriver driver = new()
        {
            WindowStateAsync = Sequence(EditSnapshot, EditSnapshot)
        };
        driver.SetActionResult(Success());

        VerifyAfterActionRequest request = new(
            CorrelationId.New(),
            42,
            100,
            VerifyAfterActionSpec.SetValue(new ElementReference(role: "Edit"), "expected value"),
            VerifyAfterPostcondition.ValueEquals("expected value", new ElementReference(role: "Edit")));

        OperationResult result = await RunAsync(driver, request);

        Assert.AreEqual(OperationOutcome.Committed, result.Outcome);
        Assert.IsTrue(result.Evidence.Any(e => e.Kind == VerificationEvidenceKind.ExternalSideEffectObservation && e.Code == "element_value_observed"));
        Assert.AreEqual("set_value", driver.Calls.Single());
    }

    [TestMethod]
    public async Task ObserveOnlyCommitsWhenTheRequestedStateAlreadyHolds()
    {
        ScriptedDriver driver = new()
        {
            WindowStateAsync = Sequence(
                () => Calculator("Display is 7", "s00000001"),
                () => Calculator("Display is 7", "s00000002"))
        };

        VerifyAfterActionRequest request = new(
            CorrelationId.New(),
            42,
            100,
            VerifyAfterActionSpec.ObserveOnly(),
            VerifyAfterPostcondition.LabelContains("Display is 7", DisplayText));

        OperationResult result = await RunAsync(driver, request);

        Assert.AreEqual(OperationOutcome.Committed, result.Outcome);
        Assert.IsTrue(driver.Dispatched.Count == 0, "Observe-only must never dispatch an action.");
    }

    // ---------------------------------------------------------------- no commitment without proof

    [TestMethod]
    public async Task SucceededActionWithoutProvenStateIsIndeterminateNotCommitted()
    {
        ScriptedDriver driver = new()
        {
            WindowStateAsync = Sequence(
                () => Calculator("Display is 0", "s00000001"),
                () => Calculator("Display is 0", "s00000002"))
        };
        driver.SetActionResult(Success());

        OperationResult result = await RunAsync(driver, ElementClickRequest());

        Assert.AreEqual(OperationOutcome.Indeterminate, result.Outcome);
        Assert.IsFalse(result.Evidence.Any(e => e.Kind == VerificationEvidenceKind.ExternalSideEffectObservation),
            "An unproven read-back must never commit.");
        Assert.IsTrue(result.Evidence.Any(e => e.Code == "verification_failed"));
    }

    [TestMethod]
    public async Task DriverSucceededReturnAloneIsNeverCommitmentEvidence()
    {
        ScriptedDriver driver = new()
        {
            WindowStateAsync = Sequence(
                () => Calculator("Display is 0", "s00000001"),
                () => Calculator("Display is 0", "s00000002"))
        };
        driver.SetActionResult(Success());

        OperationResult result = await RunAsync(driver, ElementClickRequest());

        Assert.IsTrue(result.Evidence.Any(e => e.Kind == VerificationEvidenceKind.OsApiReturn && e.Code == "cua_action_succeeded"),
            "The driver success return must be recorded as diagnostic evidence only.");
        Assert.IsFalse(result.Evidence.Any(e => e.Kind == VerificationEvidenceKind.ExternalSideEffectObservation));
    }

    // ---------------------------------------------------------------- refusals

    [TestMethod]
    public async Task BackgroundUnavailableRefusalMapsToRefused()
    {
        ScriptedDriver driver = new() { WindowState = () => Calculator("Display is 0", "s00000001") };
        driver.SetActionResult(Refusal("background_unavailable", "the target window cannot accept background input"));

        OperationResult result = await RunAsync(driver, ElementClickRequest());

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("background_unavailable", result.Refusal!.Code);
        Assert.AreEqual(1, driver.GetWindowStateCalls, "A refused action must not be followed by a read-back.");
    }

    [TestMethod]
    public async Task StaleIdentityRefusalMapsToRefused()
    {
        ScriptedDriver driver = new() { WindowState = () => Calculator("Display is 0", "s00000001") };
        driver.SetActionResult(Refusal("stale_identity", "element token is stale"));

        OperationResult result = await RunAsync(driver, ElementClickRequest());

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("stale_identity", result.Refusal!.Code);
    }

    [TestMethod]
    public async Task AmbiguousTargetRefusalMapsToRefused()
    {
        ScriptedDriver driver = new() { WindowState = () => Calculator("Display is 0", "s00000001") };
        driver.SetActionResult(Refusal("ambiguous_target", "multiple candidates"));

        OperationResult result = await RunAsync(driver, ElementClickRequest());

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("ambiguous_target", result.Refusal!.Code);
    }

    [TestMethod]
    public async Task PermissionRefusalMapsToRefused()
    {
        ScriptedDriver driver = new() { WindowState = () => Calculator("Display is 0", "s00000001") };
        driver.SetActionResult(Refusal("driver_permission_denied", "permission denied"));

        OperationResult result = await RunAsync(driver, ElementClickRequest());

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("driver_permission_denied", result.Refusal!.Code);
    }

    [TestMethod]
    public async Task ActionTargetMissingBeforeDispatchIsRefused()
    {
        // No "Seven" element in the snapshot; the action target cannot be resolved.
        WindowStateSnapshot noSeven = new(
            42, 100, "Calculator", "Calculator", null,
            [new AccessibilityElementInfo(8, "Text", "Display is 0", null, true, false, [], null, null, 2, "s00000001:8")],
            null, 1, null, null, "s00000001");
        ScriptedDriver driver = new() { WindowState = () => noSeven };

        OperationResult result = await RunAsync(driver, ElementClickRequest());

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("target_not_found", result.Refusal!.Code);
        Assert.IsTrue(driver.Dispatched.Count == 0, "No dispatch may occur before the target is resolved.");
    }

    [TestMethod]
    public async Task PostconditionElementMissingBeforeDispatchIsRefused()
    {
        ScriptedDriver driver = new() { WindowState = () => Calculator("Display is 0", "s00000001") };

        OperationResult result = await RunAsync(driver, ElementClickRequest(
            postcondition: VerifyAfterPostcondition.LabelContains("nonexistent state", new ElementReference(role: "Text", nameContains: "NoSuchLabel"))));

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("postcondition_target_missing", result.Refusal!.Code);
        Assert.IsTrue(driver.Dispatched.Count == 0, "No dispatch may occur when the postcondition element is missing.");
    }

    [TestMethod]
    public async Task CancellationBeforeDispatchIsRefused()
    {
        ScriptedDriver driver = new() { WindowState = () => Calculator("Display is 0", "s00000001") };
        using CancellationTokenSource cts = new();
        cts.Cancel();

        OperationResult result = await RunAsync(driver, ElementClickRequest(), cts.Token);

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("cancelled", result.Refusal!.Code);
        Assert.IsTrue(driver.Dispatched.Count == 0);
    }

    // ---------------------------------------------------------------- read-back unavailable

    [TestMethod]
    public async Task ReadBackUnavailableAfterDispatchIsIndeterminate()
    {
        int calls = 0;
        ScriptedDriver driver = new()
        {
            WindowStateAsync = () =>
            {
                calls++;
                return calls == 1
                    ? Task.FromResult(Calculator("Display is 0", "s00000001"))
                    : throw new DriverProtocolException("the window exited");
            }
        };
        driver.SetActionResult(Success());

        OperationResult result = await RunAsync(driver, ElementClickRequest());

        Assert.AreEqual(OperationOutcome.Indeterminate, result.Outcome);
        Assert.IsTrue(result.Evidence.Any(e => e.Code == "verification_unavailable"));
    }

    [TestMethod]
    public async Task ReadBackUnavailableWithoutDispatchIsRefusedTargetExited()
    {
        int calls = 0;
        ScriptedDriver driver = new()
        {
            WindowStateAsync = () =>
            {
                calls++;
                return calls == 1
                    ? Task.FromResult(Calculator("Display is 0", "s00000001"))
                    : throw new DriverProtocolException("the window exited");
            }
        };

        VerifyAfterActionRequest request = new(
            CorrelationId.New(),
            42,
            100,
            VerifyAfterActionSpec.ObserveOnly(),
            VerifyAfterPostcondition.LabelContains("Display is 7", DisplayText));

        OperationResult result = await RunAsync(driver, request);

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("target_exited", result.Refusal!.Code);
    }

    // ---------------------------------------------------------------- driver faults

    [TestMethod]
    public async Task MissingDriverIsRefusedAsUnavailable()
    {
        ScriptedDriver driver = new()
        {
            InitializeBehavior = (_) => throw new DriverUnavailableException("not installed")
        };

        OperationResult result = await RunAsync(driver, ElementClickRequest());

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("driver_unavailable", result.Refusal!.Code);
        Assert.IsTrue(driver.Dispatched.Count == 0);
    }

    [TestMethod]
    public async Task DisconnectedDriverDuringDispatchIsFailed()
    {
        ScriptedDriver driver = new()
        {
            WindowState = () => Calculator("Display is 0", "s00000001"),
            ClickOverride = (_, _) => throw new DriverDisconnectedException("connection lost")
        };
        driver.SetActionResult(Success());

        OperationResult result = await RunAsync(driver, ElementClickRequest());

        Assert.AreEqual(OperationOutcome.Failed, result.Outcome);
        Assert.AreEqual("driver_error", result.Failure!.Code);
    }

    // ---------------------------------------------------------------- delivery modes

    [TestMethod]
    public async Task ForegroundDeliveryIsExplicitAndRecorded()
    {
        ScriptedDriver driver = new()
        {
            WindowState = () => Calculator("Display is 0", "s00000001"),
            WindowStateAsync = async () => await Task.FromResult(Calculator("Display is 7", "s00000002"))
        };
        driver.SetActionResult(new DriverActionResult(
            DriverActionStatus.Succeeded, code: null, "ok", DriverDeliveryMode.Foreground, [], """{"delivery":{"mode":"foreground"},"route":"pixel","effect":"unverifiable"}"""));

        OperationResult result = await RunAsync(driver, ElementClickRequest(DriverDeliveryMode.Foreground));

        Assert.AreEqual(OperationOutcome.Committed, result.Outcome);
        ClickRequest dispatched = (ClickRequest)driver.Dispatched.Single();
        Assert.AreEqual(DriverDeliveryMode.Foreground, dispatched.DeliveryMode, "Foreground must be the explicitly requested mode, never a silent fallback.");
        Assert.IsTrue(result.Evidence.Any(e => e.Code == "verify_after_action_started" && e.Description.Contains("foreground", StringComparison.OrdinalIgnoreCase)));
    }

    // ---------------------------------------------------------------- request validation

    [TestMethod]
    public void ElementReferenceRequiresAStableConstraint()
    {
        _ = Assert.Throws<ArgumentException>(() => new ElementReference(role: null, nameContains: null));
        _ = Assert.Throws<ArgumentException>(() => new ElementReference(role: null, nameContains: null, labelEquals: null, automationId: null, index: 5),
            "An index is snapshot-local and is not a stable selector by itself.");
    }

    [TestMethod]
    public void IndexOnlyReferenceIsInvalid() =>
        Assert.Throws<ArgumentException>(() => new ElementReference(index: 5));

    [TestMethod]
    public void HotkeyActionRequiresAtLeastTwoKeys()
    {
        _ = Assert.Throws<ArgumentException>(() =>
            VerifyAfterActionSpec.Hotkey(SevenButton, ["ctrl"]));
    }

    [TestMethod]
    public void CoordinateClickAcceptsZeroAndNegativeCoordinates()
    {
        // Coordinates are representable as window-local pixels; the handler
        // validates them against the captured screenshot dimensions.
        Assert.IsNotNull(VerifyAfterActionSpec.CoordinateClick(10, 0));
        Assert.IsNotNull(VerifyAfterActionSpec.CoordinateClick(10, -5));
    }

    [TestMethod]
    public void RequestRejectsZeroPidAndWindowId()
    {
        VerifyAfterActionRequest request = ElementClickRequest();
        _ = Assert.Throws<ArgumentOutOfRangeException>(() =>
            new VerifyAfterActionRequest(CorrelationId.New(), 0, 100, request.Action, request.Postcondition));
        _ = Assert.Throws<ArgumentOutOfRangeException>(() =>
            new VerifyAfterActionRequest(CorrelationId.New(), 42, 0, request.Action, request.Postcondition));
    }

    [TestMethod]
    public void RequestRejectsUnknownDeliveryMode()
    {
        VerifyAfterActionRequest request = ElementClickRequest();
        _ = Assert.Throws<ArgumentOutOfRangeException>(() =>
            new VerifyAfterActionRequest(CorrelationId.New(), 42, 100, request.Action, request.Postcondition, deliveryMode: DriverDeliveryMode.Unknown));
    }

    [TestMethod]
    public void PresentAndAbsentAreSeparateDesiredStatesFromTransitions()
    {
        VerifyAfterPostcondition present = VerifyAfterPostcondition.Present(new ElementReference(role: "Text"));
        Assert.AreEqual(VerifyAfterPostconditionKind.Present, present.Kind);
        Assert.IsFalse(present.IsTransition);

        VerifyAfterPostcondition absent = VerifyAfterPostcondition.Absent(new ElementReference(role: "Text"));
        Assert.AreEqual(VerifyAfterPostconditionKind.Absent, absent.Kind);
        Assert.IsFalse(absent.IsTransition);

        VerifyAfterPostcondition appears = VerifyAfterPostcondition.ElementAppears(new ElementReference(role: "Text"));
        Assert.AreEqual(VerifyAfterPostconditionKind.ElementAppears, appears.Kind);
        Assert.IsTrue(appears.IsTransition);

        VerifyAfterPostcondition disappears = VerifyAfterPostcondition.ElementDisappears(new ElementReference(role: "Text"));
        Assert.AreEqual(VerifyAfterPostconditionKind.ElementDisappears, disappears.Kind);
        Assert.IsTrue(disappears.IsTransition);
    }

    // ---------------------------------------------------------------- deterministic resolution

    [TestMethod]
    public async Task DuplicateActionTargetMatchesRefuseWithAmbiguousTargetAndNoDispatch()
    {
        WindowStateSnapshot twoSevens = new(
            42,
            100,
            "Calculator",
            "Calculator",
            new WindowBounds(0, 0, 400, 500),
            new[]
            {
                new AccessibilityElementInfo(8, "Text", "Display is 0", null, true, false, [], null, null, 2, "s1:8"),
                new AccessibilityElementInfo(26, "Button", "Seven", null, true, false, ["invoke"], null, null, 3, "s1:26"),
                new AccessibilityElementInfo(27, "Button", "Seven", null, true, false, ["invoke"], null, null, 3, "s1:27")
            },
            treeMarkdown: null,
            totalElementCount: 3,
            screenshot: CalculatorShot,
            captureCoverage: null,
            "s1");
        ScriptedDriver driver = new() { WindowState = () => twoSevens };

        OperationResult result = await RunAsync(driver, ElementClickRequest());

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("ambiguous_target", result.Refusal!.Code);
        Assert.IsTrue(driver.Dispatched.Count == 0, "A duplicate selector match must never dispatch.");
    }

    [TestMethod]
    public async Task DuplicatePostconditionMatchesRefuseWithAmbiguousTargetAndNoDispatch()
    {
        WindowStateSnapshot twoDisplays = new(
            42,
            100,
            "Calculator",
            "Calculator",
            new WindowBounds(0, 0, 400, 500),
            new[]
            {
                new AccessibilityElementInfo(8, "Text", "Display is 7", null, true, false, [], null, null, 2, "s1:8"),
                new AccessibilityElementInfo(9, "Text", "Display is 7", null, true, false, [], null, null, 2, "s1:9"),
                new AccessibilityElementInfo(26, "Button", "Seven", null, true, false, ["invoke"], null, null, 3, "s1:26")
            },
            treeMarkdown: null,
            totalElementCount: 3,
            screenshot: CalculatorShot,
            captureCoverage: null,
            "s1");
        ScriptedDriver driver = new() { WindowState = () => twoDisplays };

        OperationResult result = await RunAsync(driver, ElementClickRequest(
            postcondition: VerifyAfterPostcondition.LabelContains("Display is 7", new ElementReference(role: "Text", nameContains: "Display is"))));

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("ambiguous_target", result.Refusal!.Code);
        Assert.IsTrue(driver.Dispatched.Count == 0, "An ambiguous postcondition must never dispatch.");
    }

    [TestMethod]
    public async Task ExactLabelNarrowingResolvesAUniqueTarget()
    {
        WindowStateSnapshot snapshot = new(
            42,
            100,
            "Calculator",
            "Calculator",
            new WindowBounds(0, 0, 400, 500),
            new[]
            {
                new AccessibilityElementInfo(8, "Text", "Display is 0", null, true, false, [], null, null, 2, "s1:8"),
                new AccessibilityElementInfo(26, "Button", "Seven", null, true, false, ["invoke"], null, null, 3, "s1:26"),
                new AccessibilityElementInfo(27, "Button", "Seven Extra", null, true, false, ["invoke"], null, null, 3, "s1:27")
            },
            treeMarkdown: null,
            totalElementCount: 3,
            screenshot: CalculatorShot,
            captureCoverage: null,
            "s1");
        ScriptedDriver driver = new()
        {
            WindowStateAsync = Sequence(
                () => snapshot,
                () => Calculator("Display is 7", "s2"))
        };
        driver.SetActionResult(Success());

        VerifyAfterActionRequest request = new(
            CorrelationId.New(),
            42,
            100,
            VerifyAfterActionSpec.ElementClick(new ElementReference(role: "Button", labelEquals: "Seven")),
            VerifyAfterPostcondition.LabelContains("Display is 7", DisplayText));

        OperationResult result = await RunAsync(driver, request);

        Assert.AreEqual(OperationOutcome.Committed, result.Outcome);
        ClickRequest dispatched = (ClickRequest)driver.Dispatched.Single();
        Assert.AreEqual("s1:26", dispatched.ElementTarget!.ElementToken, "The exact label must resolve to the unique 'Seven' button, not the substring match.");
    }

    [TestMethod]
    public async Task AutomationIdNarrowingResolvesUniquely()
    {
        WindowStateSnapshot snapshot = new(
            42,
            100,
            "Calculator",
            "Calculator",
            new WindowBounds(0, 0, 400, 500),
            new[]
            {
                new AccessibilityElementInfo(8, "Text", "Display is 0", null, true, false, [], null, null, 2, "s1:8", automationId: "DisplayText"),
                new AccessibilityElementInfo(26, "Button", "Seven", null, true, false, ["invoke"], null, null, 3, "s1:26", automationId: "num7Button"),
                new AccessibilityElementInfo(27, "Button", "Seven", null, true, false, ["invoke"], null, null, 3, "s1:27", automationId: "num7ButtonAlt")
            },
            treeMarkdown: null,
            totalElementCount: 3,
            screenshot: CalculatorShot,
            captureCoverage: null,
            "s1");
        ScriptedDriver driver = new()
        {
            WindowStateAsync = Sequence(
                () => snapshot,
                () => Calculator("Display is 7", "s2"))
        };
        driver.SetActionResult(Success());

        VerifyAfterActionRequest request = new(
            CorrelationId.New(),
            42,
            100,
            VerifyAfterActionSpec.ElementClick(new ElementReference(role: "Button", automationId: "num7Button")),
            VerifyAfterPostcondition.LabelContains("Display is 7", DisplayText));

        OperationResult result = await RunAsync(driver, request);

        Assert.AreEqual(OperationOutcome.Committed, result.Outcome);
        ClickRequest dispatched = (ClickRequest)driver.Dispatched.Single();
        Assert.AreEqual("s1:26", dispatched.ElementTarget!.ElementToken, "The automation id must resolve to the unique button, not the shared label.");
    }

    [TestMethod]
    public async Task StaleIndexCannotSilentlySelectADifferentElement()
    {
        // index 27 is the 'Seven Extra' button, so an exact-label reference to
        // 'Seven' at index 27 must not resolve to an arbitrary element.
        WindowStateSnapshot snapshot = new(
            42,
            100,
            "Calculator",
            "Calculator",
            new WindowBounds(0, 0, 400, 500),
            new[]
            {
                new AccessibilityElementInfo(26, "Button", "Seven", null, true, false, ["invoke"], null, null, 3, "s1:26"),
                new AccessibilityElementInfo(27, "Button", "Seven Extra", null, true, false, ["invoke"], null, null, 3, "s1:27")
            },
            treeMarkdown: null,
            totalElementCount: 2,
            screenshot: CalculatorShot,
            captureCoverage: null,
            "s1");
        ScriptedDriver driver = new() { WindowState = () => snapshot };

        VerifyAfterActionRequest request = new(
            CorrelationId.New(),
            42,
            100,
            VerifyAfterActionSpec.ElementClick(new ElementReference(labelEquals: "Seven", index: 27)),
            VerifyAfterPostcondition.Present(DisplayText));

        OperationResult result = await RunAsync(driver, request);

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("target_not_found", result.Refusal!.Code, "An index pointing at a mismatching element must not silently retarget.");
        Assert.IsTrue(driver.Dispatched.Count == 0);
    }

    // ---------------------------------------------------------------- truncated snapshots

    [TestMethod]
    public async Task TruncatedPreActionSnapshotRefusesInsteadOfDefinitiveNotFound()
    {
        // totalElementCount exceeds the returned element count: the search was
        // incomplete, so a definitive not-found must never be reported.
        WindowStateSnapshot truncated = new(
            42,
            100,
            "Calculator",
            "Calculator",
            new WindowBounds(0, 0, 400, 500),
            new[]
            {
                new AccessibilityElementInfo(8, "Text", "Display is 0", null, true, false, [], null, null, 2, "s1:8")
            },
            treeMarkdown: null,
            totalElementCount: 10,
            screenshot: CalculatorShot,
            captureCoverage: null,
            "s1");
        ScriptedDriver driver = new() { WindowState = () => truncated };

        OperationResult result = await RunAsync(driver, ElementClickRequest());

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("snapshot_incomplete", result.Refusal!.Code);
        Assert.IsTrue(driver.Dispatched.Count == 0, "No dispatch may occur from an incomplete snapshot.");
    }

    [TestMethod]
    public async Task TruncatedSnapshotDoesNotReportFalseDefinitiveAbsence()
    {
        // The "Seven" target is not visible AND the snapshot is truncated: the
        // correct finding is snapshot_incomplete, never target_not_found.
        WindowStateSnapshot truncated = new(
            42,
            100,
            "Calculator",
            "Calculator",
            new WindowBounds(0, 0, 400, 500),
            new[]
            {
                new AccessibilityElementInfo(8, "Text", "Display is 0", null, true, false, [], null, null, 2, "s1:8")
            },
            treeMarkdown: null,
            totalElementCount: 9,
            screenshot: CalculatorShot,
            captureCoverage: null,
            "s1");
        ScriptedDriver driver = new() { WindowState = () => truncated };

        OperationResult result = await RunAsync(driver, ElementClickRequest());

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("snapshot_incomplete", result.Refusal!.Code);
        Assert.IsTrue(driver.Dispatched.Count == 0);
    }

    [TestMethod]
    public async Task TruncatedPostActionSnapshotIsIndeterminateNotCommitted()
    {
        // The post-action snapshot is truncated and the element never appears in
        // what was observed; absence cannot be proven, so the outcome must not be
        // a definitive committed or a definitive contradiction.
        int calls = 0;
        ScriptedDriver driver = new()
        {
            WindowStateAsync = () =>
            {
                calls++;
                if (calls == 1)
                {
                    return Task.FromResult(Calculator("Display is 0", "s1"));
                }

                WindowStateSnapshot truncated = new(
                    42,
                    100,
                    "Calculator",
                    "Calculator",
                    new WindowBounds(0, 0, 400, 500),
                    new[]
                    {
                        new AccessibilityElementInfo(8, "Text", "Display is 0", null, true, false, [], null, null, 2, "s2:8")
                    },
                    treeMarkdown: null,
                    totalElementCount: 12,
                    screenshot: CalculatorShot,
                    captureCoverage: null,
                    "s2");
                return Task.FromResult(truncated);
            }
        };
        driver.SetActionResult(Success());

        OperationResult result = await RunAsync(driver, ElementClickRequest());

        Assert.AreEqual(OperationOutcome.Indeterminate, result.Outcome);
        Assert.IsTrue(result.Evidence.Any(e => e.Code == "verification_unavailable"));
        Assert.IsFalse(result.Evidence.Any(e => e.Kind == VerificationEvidenceKind.ExternalSideEffectObservation));
    }

    // ---------------------------------------------------------------- window identity

    [TestMethod]
    public async Task IdentityHintMismatchRefusesStaleIdentityBeforeDispatch()
    {
        ScriptedDriver driver = new() { WindowState = () => Calculator("Display is 0", "s00000001") };
        VerifyAfterActionRequest baseRequest = ElementClickRequest();
        VerifyAfterActionRequest hinted = new(
            baseRequest.CorrelationId,
            42,
            100,
            baseRequest.Action,
            baseRequest.Postcondition,
            identityHint: new WindowIdentityHint(appName: "Notepad"));

        OperationResult result = await RunAsync(driver, hinted);

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("stale_identity", result.Refusal!.Code);
        Assert.IsTrue(driver.Dispatched.Count == 0, "A contradictory window identity must never dispatch.");
    }

    [TestMethod]
    public async Task WindowNoLongerOwnedByPidRefusesStaleIdentityBeforeDispatch()
    {
        ScriptedDriver driver = new()
        {
            WindowState = () => Calculator("Display is 0", "s00000001"),
            ListWindowsBehavior = (_, _, _) => Task.FromResult<IReadOnlyList<WindowInfo>>(Array.Empty<WindowInfo>())
        };
        driver.SetActionResult(Success());

        OperationResult result = await RunAsync(driver, ElementClickRequest());

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("stale_identity", result.Refusal!.Code);
        Assert.IsTrue(driver.Dispatched.Count == 0, "PID/HWND reuse must refuse before any dispatch.");
    }

    [TestMethod]
    public async Task SameApplicationWindowReplacementBeforeDispatchRefusesStaleIdentity()
    {
        // The UIA runtime id differs: the same application destroyed and
        // recreated the window on the same handle. Windows exposes the
        // replacement through the identity probe.
        FakeIdentityProbe probe = new()
        {
            IsSameResult = false
        };
        ScriptedDriver driver = new() { WindowState = () => Calculator("Display is 0", "s00000001") };
        driver.SetActionResult(Success());

        OperationResult result = await RunAsync(driver, ElementClickRequest(), probe, CancellationToken.None);

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("stale_identity", result.Refusal!.Code);
        Assert.IsTrue(driver.Dispatched.Count == 0, "A replaced window must refuse before any dispatch.");
        Assert.IsTrue(probe.ProbeCalls >= 2, "The identity probe must run at baseline and again before dispatch.");
    }

    [TestMethod]
    public async Task PidReuseBeforeDispatchRefusesStaleIdentity()
    {
        // The process creation time differs: the PID was reused by a different
        // process instance even though the executable is unchanged.
        DateTimeOffset original = new(2026, 1, 1, 0, 0, 0, TimeSpan.Zero);
        DateTimeOffset reused = original.AddMinutes(1);
        FakeIdentityProbe probe = new()
        {
            Baseline = FakeIdentityProbe.Evidence(processCreated: original, runtimeId: "1/2/3"),
            CurrentFactory = _ => FakeIdentityProbe.Evidence(processCreated: reused, runtimeId: "1/2/3")
        };
        ScriptedDriver driver = new() { WindowState = () => Calculator("Display is 0", "s00000001") };

        OperationResult result = await RunAsync(driver, ElementClickRequest(), probe, CancellationToken.None);

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("stale_identity", result.Refusal!.Code);
        Assert.IsTrue(driver.Dispatched.Count == 0);
    }

    [TestMethod]
    public async Task InaccessibleProcessBeforeDispatchFailsClosed()
    {
        // The baseline carried strong identity evidence but the current probe
        // cannot observe it: fail closed rather than dispatch into uncertainty.
        FakeIdentityProbe probe = new()
        {
            CurrentFactory = _ => null
        };
        ScriptedDriver driver = new() { WindowState = () => Calculator("Display is 0", "s00000001") };

        OperationResult result = await RunAsync(driver, ElementClickRequest(), probe, CancellationToken.None);

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("stale_identity", result.Refusal!.Code);
        Assert.IsTrue(driver.Dispatched.Count == 0);
    }

    [TestMethod]
    public async Task ProbeFaultBeforeDispatchFailsClosed()
    {
        FakeIdentityProbe probe = new()
        {
            CurrentFactory = _ => throw new InvalidOperationException("probe fault")
        };
        ScriptedDriver driver = new() { WindowState = () => Calculator("Display is 0", "s00000001") };

        OperationResult result = await RunAsync(driver, ElementClickRequest(), probe, CancellationToken.None);

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("stale_identity", result.Refusal!.Code);
        Assert.IsTrue(driver.Dispatched.Count == 0, "A probe fault must never dispatch.");
    }

    [TestMethod]
    public async Task SubstitutedWindowAfterDispatchIsIndeterminate()
    {
        int calls = 0;
        ScriptedDriver driver = new()
        {
            WindowStateAsync = () =>
            {
                calls++;
                if (calls == 1)
                {
                    return Task.FromResult(Calculator("Display is 0", "s1"));
                }

                WindowStateSnapshot substituted = new(
                    42,
                    100,
                    "Notepad",
                    "Notepad",
                    new WindowBounds(0, 0, 400, 500),
                    new[]
                    {
                        new AccessibilityElementInfo(1, "Document", "text", "expected value", true, false, [], null, null, 2, "s2:1")
                    },
                    treeMarkdown: null,
                    totalElementCount: 1,
                    screenshot: CalculatorShot,
                    captureCoverage: null,
                    "s2");
                return Task.FromResult(substituted);
            }
        };
        driver.SetActionResult(Success());
        FakeIdentityProbe probe = new()
        {
            Baseline = FakeIdentityProbe.Evidence(processCreated: new DateTimeOffset(2026, 1, 1, 0, 0, 0, TimeSpan.Zero), runtimeId: "1/2/3"),
            CurrentFactory = call => call <= 2
                ? FakeIdentityProbe.Evidence(processCreated: new DateTimeOffset(2026, 1, 1, 0, 0, 0, TimeSpan.Zero), runtimeId: "1/2/3")
                : FakeIdentityProbe.Evidence(processCreated: new DateTimeOffset(2026, 1, 1, 0, 0, 0, TimeSpan.Zero), runtimeId: "9/9/9")
        };

        OperationResult result = await RunAsync(driver, ElementClickRequest(), probe, CancellationToken.None);

        Assert.AreEqual(OperationOutcome.Indeterminate, result.Outcome, "A substituted window after dispatch cannot be proven and is indeterminate.");
        Assert.IsTrue(result.Evidence.Any(e => e.Code == "verification_unavailable"));
        Assert.IsFalse(result.Evidence.Any(e => e.Kind == VerificationEvidenceKind.ExternalSideEffectObservation));
    }

    [TestMethod]
    public async Task SubstitutedWindowWithObserveOnlyRefusesStaleIdentity()
    {
        int calls = 0;
        ScriptedDriver driver = new()
        {
            WindowStateAsync = () =>
            {
                calls++;
                if (calls == 1)
                {
                    return Task.FromResult(Calculator("Display is 0", "s1"));
                }

                WindowStateSnapshot substituted = new(
                    42,
                    100,
                    "Notepad",
                    "Notepad",
                    new WindowBounds(0, 0, 400, 500),
                    new[]
                    {
                        new AccessibilityElementInfo(1, "Document", "text", null, true, false, [], null, null, 2, "s2:1")
                    },
                    treeMarkdown: null,
                    totalElementCount: 1,
                    screenshot: CalculatorShot,
                    captureCoverage: null,
                    "s2");
                return Task.FromResult(substituted);
            }
        };
        FakeIdentityProbe probe = new()
        {
            Baseline = FakeIdentityProbe.Evidence(processCreated: new DateTimeOffset(2026, 1, 1, 0, 0, 0, TimeSpan.Zero), runtimeId: "1/2/3"),
            CurrentFactory = call => call == 1
                ? FakeIdentityProbe.Evidence(processCreated: new DateTimeOffset(2026, 1, 1, 0, 0, 0, TimeSpan.Zero), runtimeId: "1/2/3")
                : FakeIdentityProbe.Evidence(processCreated: new DateTimeOffset(2026, 1, 1, 0, 0, 0, TimeSpan.Zero), runtimeId: "9/9/9")
        };

        VerifyAfterActionRequest request = new(
            CorrelationId.New(),
            42,
            100,
            VerifyAfterActionSpec.ObserveOnly(),
            VerifyAfterPostcondition.LabelContains("Display is 7", DisplayText));

        OperationResult result = await RunAsync(driver, request, probe, CancellationToken.None);

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("stale_identity", result.Refusal!.Code);
    }

    [TestMethod]
    public async Task LegitimateTitleChangeIsNotTreatedAsReplacement()
    {
        // A changed window title with an unchanged identity must not look like
        // replacement; the postcondition still evaluates normally.
        int calls = 0;
        ScriptedDriver driver = new()
        {
            WindowStateAsync = () =>
            {
                calls++;
                if (calls == 1)
                {
                    return Task.FromResult(Calculator("Display is 0", "s1"));
                }

                WindowStateSnapshot retitled = new(
                    42,
                    100,
                    "Calculator - My Calculation",
                    "Calculator",
                    new WindowBounds(50, 50, 400, 500),
                    new[]
                    {
                        new AccessibilityElementInfo(8, "Text", "Display is 7", null, true, false, [], null, null, 2, "s2:8"),
                        new AccessibilityElementInfo(26, "Button", "Seven", null, true, false, ["invoke"], null, null, 3, "s2:26")
                    },
                    treeMarkdown: null,
                    totalElementCount: 2,
                    screenshot: CalculatorShot,
                    captureCoverage: null,
                    "s2");
                return Task.FromResult(retitled);
            }
        };
        driver.SetActionResult(Success());

        OperationResult result = await RunAsync(driver, ElementClickRequest());

        Assert.AreEqual(OperationOutcome.Committed, result.Outcome, "A legitimate title change must not be mistaken for window replacement.");
    }

    // ---------------------------------------------------------------- coordinate actions

    [TestMethod]
    public async Task CoordinateClickDispatchesBoundToTheRequestedWindow()
    {
        ScriptedDriver driver = new()
        {
            WindowStateAsync = Sequence(
                () => Calculator("Display is 0", "s00000001"),
                () => Calculator("Display is 7", "s00000002"))
        };
        driver.SetActionResult(Success());

        VerifyAfterActionRequest request = new(
            CorrelationId.New(),
            42,
            100,
            VerifyAfterActionSpec.CoordinateClick(50, 60),
            VerifyAfterPostcondition.LabelContains("Display is 7", DisplayText));

        OperationResult result = await RunAsync(driver, request);

        Assert.AreEqual(OperationOutcome.Committed, result.Outcome);
        ClickRequest dispatched = (ClickRequest)driver.Dispatched.Single();
        Assert.AreEqual(100UL, dispatched.WindowId, "A coordinate click must stay bound to the intended window at the driver.");
        Assert.AreEqual(50, dispatched.X);
        Assert.AreEqual(60, dispatched.Y);
        Assert.IsTrue(result.Evidence.Any(e => e.Code == "coordinates_validated"), "The coordinate space must be recorded in evidence.");
    }

    [TestMethod]
    public async Task CoordinatesOutsideTheCapturedScreenshotRefuseWithoutDispatch()
    {
        // The screenshot is 400x500, so x=500 is outside the window-local space.
        ScriptedDriver driver = new() { WindowState = () => Calculator("Display is 0", "s00000001") };

        VerifyAfterActionRequest request = new(
            CorrelationId.New(),
            42,
            100,
            VerifyAfterActionSpec.CoordinateClick(500, 50),
            VerifyAfterPostcondition.Present(DisplayText));

        OperationResult result = await RunAsync(driver, request);

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("coordinates_out_of_bounds", result.Refusal!.Code);
        Assert.IsTrue(driver.Dispatched.Count == 0, "An out-of-bounds coordinate must never escape to another surface.");
    }

    [TestMethod]
    public async Task CoordinatesWithoutScreenshotDimensionsRefuseWithoutDispatch()
    {
        WindowStateSnapshot noShot = new(
            42,
            100,
            "Calculator",
            "Calculator",
            new WindowBounds(0, 0, 400, 500),
            new[]
            {
                new AccessibilityElementInfo(26, "Button", "Seven", null, true, false, ["invoke"], null, null, 3, "s1:26")
            },
            treeMarkdown: null,
            totalElementCount: 1,
            screenshot: null,
            captureCoverage: null,
            "s1");
        ScriptedDriver driver = new() { WindowState = () => noShot };

        VerifyAfterActionRequest request = new(
            CorrelationId.New(),
            42,
            100,
            VerifyAfterActionSpec.CoordinateClick(10, 10),
            VerifyAfterPostcondition.Present(new ElementReference(role: "Button", nameContains: "Seven")));

        OperationResult result = await RunAsync(driver, request);

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("coordinates_unavailable", result.Refusal!.Code);
        Assert.IsTrue(driver.Dispatched.Count == 0);
    }

    [TestMethod]
    public async Task InconsistentScreenshotAndWindowDimensionsRefuse()
    {
        // Screenshot 800x100 against window bounds 400x500: independent X and Y
        // scale factors disagree, so the coordinate space is unreliable.
        WindowStateSnapshot inconsistent = new(
            42,
            100,
            "Calculator",
            "Calculator",
            new WindowBounds(0, 0, 400, 500),
            new[]
            {
                new AccessibilityElementInfo(26, "Button", "Seven", null, true, false, ["invoke"], null, null, 3, "s1:26")
            },
            treeMarkdown: null,
            totalElementCount: 1,
            screenshot: new ScreenCaptureInfo(null, "image/png", 800, 100),
            captureCoverage: null,
            "s1");
        ScriptedDriver driver = new() { WindowState = () => inconsistent };

        VerifyAfterActionRequest request = new(
            CorrelationId.New(),
            42,
            100,
            VerifyAfterActionSpec.CoordinateClick(50, 50),
            VerifyAfterPostcondition.Present(new ElementReference(role: "Button", nameContains: "Seven")));

        OperationResult result = await RunAsync(driver, request);

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("coordinates_unavailable", result.Refusal!.Code);
        Assert.IsTrue(driver.Dispatched.Count == 0);
    }

    [TestMethod]
    public async Task NonUnityScaleFactorsAreRecordedAsDiagnostics()
    {
        // Screenshot 800x1000 vs window bounds 400x500: scale factors are 2.0,
        // which is consistent, and are recorded without assuming a scale of one.
        WindowStateSnapshot scaled = new(
            42,
            100,
            "Calculator",
            "Calculator",
            new WindowBounds(0, 0, 400, 500),
            new[]
            {
                new AccessibilityElementInfo(8, "Text", "Display is 0", null, true, false, [], null, null, 2, "s1:8"),
                new AccessibilityElementInfo(26, "Button", "Seven", null, true, false, ["invoke"], null, null, 3, "s1:26")
            },
            treeMarkdown: null,
            totalElementCount: 2,
            screenshot: new ScreenCaptureInfo(null, "image/png", 800, 1000),
            captureCoverage: null,
            "s1");
        ScriptedDriver driver = new()
        {
            WindowStateAsync = Sequence(
                () => scaled,
                () => Calculator("Display is 7", "s2"))
        };
        driver.SetActionResult(Success());

        VerifyAfterActionRequest request = new(
            CorrelationId.New(),
            42,
            100,
            VerifyAfterActionSpec.CoordinateClick(100, 200),
            VerifyAfterPostcondition.LabelContains("Display is 7", DisplayText));

        OperationResult result = await RunAsync(driver, request);

        Assert.AreEqual(OperationOutcome.Committed, result.Outcome);
        Assert.IsTrue(result.Evidence.Any(e => e.Code == "coordinates_validated" && e.Description.Contains("scale x=2", StringComparison.OrdinalIgnoreCase)),
            "The independently calculated scale factors must be recorded.");
    }

    // ---------------------------------------------------------------- delivery-mode honesty

    [TestMethod]
    public void ForegroundWithSetValueIsRejectedAtConstruction()
    {
        VerifyAfterActionRequest seed = ElementClickRequest();
        VerifyAfterPostcondition post = VerifyAfterPostcondition.ValueEquals("x", new ElementReference(role: "Edit"));
        _ = Assert.Throws<ArgumentException>(() => new VerifyAfterActionRequest(
            seed.CorrelationId,
            42,
            100,
            VerifyAfterActionSpec.SetValue(new ElementReference(role: "Edit"), "x"),
            post,
            deliveryMode: DriverDeliveryMode.Foreground));
    }

    [TestMethod]
    public void ForegroundWithTypeTextIsRejectedAtConstruction()
    {
        VerifyAfterActionRequest seed = ElementClickRequest();
        _ = Assert.Throws<ArgumentException>(() => new VerifyAfterActionRequest(
            seed.CorrelationId,
            42,
            100,
            VerifyAfterActionSpec.TypeText(new ElementReference(role: "Edit"), "hi"),
            VerifyAfterPostcondition.ValueEquals("hi", new ElementReference(role: "Edit")),
            deliveryMode: DriverDeliveryMode.Foreground));
    }

    [TestMethod]
    public void ForegroundWithScrollIsRejectedAtConstruction()
    {
        VerifyAfterActionRequest seed = ElementClickRequest();
        _ = Assert.Throws<ArgumentException>(() => new VerifyAfterActionRequest(
            seed.CorrelationId,
            42,
            100,
            VerifyAfterActionSpec.Scroll(ScrollDirection.Down, ScrollStep.Line),
            VerifyAfterPostcondition.Present(DisplayText),
            deliveryMode: DriverDeliveryMode.Foreground));
    }

    [TestMethod]
    public void ForegroundWithClickAndObserveOnlyAreAccepted()
    {
        VerifyAfterActionRequest seed = ElementClickRequest();
        Assert.IsNotNull(new VerifyAfterActionRequest(
            seed.CorrelationId,
            42,
            100,
            VerifyAfterActionSpec.ElementClick(SevenButton),
            VerifyAfterPostcondition.Present(DisplayText),
            deliveryMode: DriverDeliveryMode.Foreground));
        Assert.IsNotNull(new VerifyAfterActionRequest(
            seed.CorrelationId,
            42,
            100,
            VerifyAfterActionSpec.ObserveOnly(),
            VerifyAfterPostcondition.Present(DisplayText),
            deliveryMode: DriverDeliveryMode.Foreground));
    }

    [TestMethod]
    public async Task ScrollDispatchesAndCommitsWithoutAnElementTarget()
    {
        ScriptedDriver driver = new()
        {
            WindowStateAsync = Sequence(
                () => Calculator("Display is 0", "s1"),
                () => Calculator("Display is 7", "s2"))
        };
        driver.SetActionResult(Success());

        VerifyAfterActionRequest request = new(
            CorrelationId.New(),
            42,
            100,
            VerifyAfterActionSpec.Scroll(ScrollDirection.Down, ScrollStep.Line, amount: 2),
            VerifyAfterPostcondition.LabelContains("Display is 7", DisplayText));

        OperationResult result = await RunAsync(driver, request);

        Assert.AreEqual(OperationOutcome.Committed, result.Outcome);
        ScrollRequest dispatched = (ScrollRequest)driver.Dispatched.Single();
        Assert.AreEqual(100UL, dispatched.WindowId);
        Assert.AreEqual(ScrollDirection.Down, dispatched.Direction);
        Assert.AreEqual(2, dispatched.Amount);
    }

    // ---------------------------------------------------------------- eventual verification

    [TestMethod]
    public async Task DelayedUiStateEventuallyCommitsAfterExactlyOneDispatch()
    {
        ScriptedDriver driver = new()
        {
            WindowStateAsync = Sequence(
                () => Calculator("Display is 0", "s1"),
                () => Calculator("Display is 0", "s2"),
                () => Calculator("Display is 7", "s3"))
        };
        driver.SetActionResult(Success());

        OperationResult result = await RunWithSettleAsync(driver, ElementClickRequest(), TimeSpan.FromMilliseconds(250));

        Assert.AreEqual(OperationOutcome.Committed, result.Outcome);
        Assert.AreEqual(1, driver.Dispatched.Count, "The mutating action must be dispatched exactly once.");
        Assert.AreEqual("click", driver.Calls.Single());
        Assert.IsTrue(driver.GetWindowStateCalls >= 3, "Verification must re-observe until the UI settles.");
        Assert.IsTrue(result.Evidence.Any(e => e.Kind == VerificationEvidenceKind.ExternalSideEffectObservation && e.Code == "element_label_observed"));
    }

    [TestMethod]
    public async Task TimeoutAfterPossibleDispatchIsIndeterminate()
    {
        // The postcondition never becomes true; after the settle window elapses
        // the last observation is a contradiction, so the outcome is indeterminate.
        ScriptedDriver driver = new()
        {
            WindowStateAsync = Sequence(
                () => Calculator("Display is 0", "s1"),
                () => Calculator("Display is 0", "s2"))
        };
        driver.SetActionResult(Success());

        OperationResult result = await RunAsync(driver, ElementClickRequest());

        Assert.AreEqual(OperationOutcome.Indeterminate, result.Outcome);
        Assert.AreEqual(1, driver.Dispatched.Count, "The action is never retried.");
        Assert.IsTrue(result.Evidence.Any(e => e.Code == "verification_failed"));
        Assert.IsFalse(result.Evidence.Any(e => e.Kind == VerificationEvidenceKind.ExternalSideEffectObservation));
    }

    // ---------------------------------------------------------------- transition semantics

    [TestMethod]
    public async Task ElementAppearanceRequiresAnAbsentBaselineAndStablePresence()
    {
        WindowStateSnapshot pre = new(
            42, 100, "Calculator", "Calculator", new WindowBounds(0, 0, 400, 500),
            new[]
            {
                new AccessibilityElementInfo(8, "Text", "Display is 0", null, true, false, [], null, null, 2, "s1:8"),
                new AccessibilityElementInfo(26, "Button", "Seven", null, true, false, ["invoke"], null, null, 3, "s1:26")
            },
            treeMarkdown: null, totalElementCount: 2, screenshot: CalculatorShot, captureCoverage: null, "s1");
        WindowStateSnapshot appeared = new(
            42, 100, "Calculator", "Calculator", new WindowBounds(0, 0, 400, 500),
            new[]
            {
                new AccessibilityElementInfo(8, "Text", "Display is 0", null, true, false, [], null, null, 2, "s2:8"),
                new AccessibilityElementInfo(26, "Button", "Seven", null, true, false, ["invoke"], null, null, 3, "s2:26"),
                new AccessibilityElementInfo(27, "Button", "History", null, true, false, [], null, null, 3, "s2:27")
            },
            treeMarkdown: null, totalElementCount: 3, screenshot: CalculatorShot, captureCoverage: null, "s2");
        ScriptedDriver driver = new()
        {
            WindowStateAsync = Sequence(() => pre, () => appeared, () => appeared)
        };
        driver.SetActionResult(Success());

        VerifyAfterActionRequest request = new(
            CorrelationId.New(),
            42,
            100,
            VerifyAfterActionSpec.ElementClick(SevenButton),
            VerifyAfterPostcondition.ElementAppears(new ElementReference(role: "Button", nameContains: "History")));

        OperationResult result = await RunAsync(driver, request);

        Assert.AreEqual(OperationOutcome.Committed, result.Outcome, "An element that appears after the action must be provable.");
        Assert.IsTrue(result.Evidence.Any(e => e.Kind == VerificationEvidenceKind.ExternalSideEffectObservation && e.Code == "element_appeared_observed"));
        Assert.AreEqual(1, driver.Dispatched.Count);
    }

    [TestMethod]
    public async Task ElementDisappearanceRequiresAPresentBaselineAndStableAbsence()
    {
        WindowStateSnapshot pre = new(
            42, 100, "Calculator", "Calculator", new WindowBounds(0, 0, 400, 500),
            new[]
            {
                new AccessibilityElementInfo(8, "Text", "Display is 0", null, true, false, [], null, null, 2, "s1:8"),
                new AccessibilityElementInfo(26, "Button", "Seven", null, true, false, ["invoke"], null, null, 3, "s1:26"),
                new AccessibilityElementInfo(27, "Button", "History", null, true, false, [], null, null, 3, "s1:27")
            },
            treeMarkdown: null, totalElementCount: 3, screenshot: CalculatorShot, captureCoverage: null, "s1");
        WindowStateSnapshot gone = new(
            42, 100, "Calculator", "Calculator", new WindowBounds(0, 0, 400, 500),
            new[]
            {
                new AccessibilityElementInfo(8, "Text", "Display is 0", null, true, false, [], null, null, 2, "s2:8"),
                new AccessibilityElementInfo(26, "Button", "Seven", null, true, false, ["invoke"], null, null, 3, "s2:26")
            },
            treeMarkdown: null, totalElementCount: 2, screenshot: CalculatorShot, captureCoverage: null, "s2");
        ScriptedDriver driver = new()
        {
            WindowStateAsync = Sequence(() => pre, () => gone, () => gone)
        };
        driver.SetActionResult(Success());

        VerifyAfterActionRequest request = new(
            CorrelationId.New(),
            42,
            100,
            VerifyAfterActionSpec.ElementClick(SevenButton),
            VerifyAfterPostcondition.ElementDisappears(new ElementReference(role: "Button", nameContains: "History")));

        OperationResult result = await RunAsync(driver, request);

        Assert.AreEqual(OperationOutcome.Committed, result.Outcome, "An element that disappears after the action must be provable.");
        Assert.IsTrue(result.Evidence.Any(e => e.Kind == VerificationEvidenceKind.ExternalSideEffectObservation && e.Code == "element_disappeared_observed"));
        Assert.AreEqual(1, driver.Dispatched.Count);
    }

    [TestMethod]
    public async Task ElementAppearsWhenAlreadyPresentIsRefusedAtBaseline()
    {
        WindowStateSnapshot pre = new(
            42, 100, "Calculator", "Calculator", new WindowBounds(0, 0, 400, 500),
            new[]
            {
                new AccessibilityElementInfo(8, "Text", "Display is 0", null, true, false, [], null, null, 2, "s1:8"),
                new AccessibilityElementInfo(27, "Button", "History", null, true, false, [], null, null, 3, "s1:27")
            },
            treeMarkdown: null, totalElementCount: 2, screenshot: CalculatorShot, captureCoverage: null, "s1");
        ScriptedDriver driver = new() { WindowState = () => pre };

        VerifyAfterActionRequest request = new(
            CorrelationId.New(),
            42,
            100,
            VerifyAfterActionSpec.ObserveOnly(),
            VerifyAfterPostcondition.ElementAppears(new ElementReference(role: "Button", nameContains: "History")));

        OperationResult result = await RunAsync(driver, request);

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("transition_baseline_violated", result.Refusal!.Code);
        Assert.IsTrue(driver.Dispatched.Count == 0);
    }

    [TestMethod]
    public async Task ElementDisappearsWhenAlreadyAbsentIsRefusedAtBaseline()
    {
        WindowStateSnapshot pre = new(
            42, 100, "Calculator", "Calculator", new WindowBounds(0, 0, 400, 500),
            new[]
            {
                new AccessibilityElementInfo(8, "Text", "Display is 0", null, true, false, [], null, null, 2, "s1:8")
            },
            treeMarkdown: null, totalElementCount: 1, screenshot: CalculatorShot, captureCoverage: null, "s1");
        ScriptedDriver driver = new() { WindowState = () => pre };

        VerifyAfterActionRequest request = new(
            CorrelationId.New(),
            42,
            100,
            VerifyAfterActionSpec.ObserveOnly(),
            VerifyAfterPostcondition.ElementDisappears(new ElementReference(role: "Button", nameContains: "History")));

        OperationResult result = await RunAsync(driver, request);

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("transition_baseline_violated", result.Refusal!.Code);
        Assert.IsTrue(driver.Dispatched.Count == 0);
    }

    [TestMethod]
    public async Task MultipleBaselineElementsForDisappearanceRefuseAsAmbiguous()
    {
        WindowStateSnapshot pre = new(
            42, 100, "Calculator", "Calculator", new WindowBounds(0, 0, 400, 500),
            new[]
            {
                new AccessibilityElementInfo(26, "Button", "History", null, true, false, [], null, null, 3, "s1:26"),
                new AccessibilityElementInfo(27, "Button", "History", null, true, false, [], null, null, 3, "s1:27")
            },
            treeMarkdown: null, totalElementCount: 2, screenshot: CalculatorShot, captureCoverage: null, "s1");
        ScriptedDriver driver = new() { WindowState = () => pre };

        VerifyAfterActionRequest request = new(
            CorrelationId.New(),
            42,
            100,
            VerifyAfterActionSpec.ObserveOnly(),
            VerifyAfterPostcondition.ElementDisappears(new ElementReference(role: "Button", nameContains: "History")));

        OperationResult result = await RunAsync(driver, request);

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("ambiguous_target", result.Refusal!.Code);
    }

    [TestMethod]
    public async Task TruncatedTransitionBaselineFailsClosed()
    {
        WindowStateSnapshot truncated = new(
            42, 100, "Calculator", "Calculator", new WindowBounds(0, 0, 400, 500),
            new[]
            {
                new AccessibilityElementInfo(8, "Text", "Display is 0", null, true, false, [], null, null, 2, "s1:8")
            },
            treeMarkdown: null, totalElementCount: 9, screenshot: CalculatorShot, captureCoverage: null, "s1");
        ScriptedDriver driver = new() { WindowState = () => truncated };

        VerifyAfterActionRequest request = new(
            CorrelationId.New(),
            42,
            100,
            VerifyAfterActionSpec.ObserveOnly(),
            VerifyAfterPostcondition.ElementAppears(new ElementReference(role: "Button", nameContains: "History")));

        OperationResult result = await RunAsync(driver, request);

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("snapshot_incomplete", result.Refusal!.Code);
    }

    [TestMethod]
    public async Task OscillatingTransitionStateIsIndeterminateNotCommitted()
    {
        WindowStateSnapshot without = new(
            42, 100, "Calculator", "Calculator", new WindowBounds(0, 0, 400, 500),
            new[]
            {
                new AccessibilityElementInfo(8, "Text", "Display is 0", null, true, false, [], null, null, 2, "s1:8"),
                new AccessibilityElementInfo(26, "Button", "Seven", null, true, false, ["invoke"], null, null, 3, "s1:26")
            },
            treeMarkdown: null, totalElementCount: 2, screenshot: CalculatorShot, captureCoverage: null, "s1");
        WindowStateSnapshot withHistory = new(
            42, 100, "Calculator", "Calculator", new WindowBounds(0, 0, 400, 500),
            new[]
            {
                new AccessibilityElementInfo(8, "Text", "Display is 0", null, true, false, [], null, null, 2, "s1:8"),
                new AccessibilityElementInfo(26, "Button", "Seven", null, true, false, ["invoke"], null, null, 3, "s1:26"),
                new AccessibilityElementInfo(27, "Button", "History", null, true, false, [], null, null, 3, "s1:27")
            },
            treeMarkdown: null, totalElementCount: 3, screenshot: CalculatorShot, captureCoverage: null, "s1");
        int calls = 0;
        ScriptedDriver driver = new()
        {
            WindowStateAsync = () =>
            {
                calls++;
                if (calls == 1)
                {
                    return Task.FromResult(without);
                }

                // Oscillates between absent and present without ever stabilizing.
                return Task.FromResult(calls % 2 == 0 ? withHistory : without);
            }
        };
        driver.SetActionResult(Success());

        VerifyAfterActionRequest request = new(
            CorrelationId.New(),
            42,
            100,
            VerifyAfterActionSpec.ElementClick(SevenButton),
            VerifyAfterPostcondition.ElementAppears(new ElementReference(role: "Button", nameContains: "History")));

        OperationResult result = await RunWithSettleAsync(driver, request, TimeSpan.FromMilliseconds(200));

        Assert.AreEqual(OperationOutcome.Indeterminate, result.Outcome, "An oscillating state must never be reported as appeared.");
        Assert.IsFalse(result.Evidence.Any(e => e.Kind == VerificationEvidenceKind.ExternalSideEffectObservation));
        Assert.AreEqual(1, driver.Dispatched.Count, "The action is never retried.");
    }

    [TestMethod]
    public async Task WindowDisappearancePostconditionCommits()
    {
        int calls = 0;
        ScriptedDriver driver = new()
        {
            WindowStateAsync = () =>
            {
                calls++;
                if (calls == 1)
                {
                    return Task.FromResult(Calculator("Display is 0", "s1"));
                }

                throw new DriverProtocolException("the window exited");
            }
        };
        driver.SetActionResult(Success());

        VerifyAfterActionRequest request = new(
            CorrelationId.New(),
            42,
            100,
            VerifyAfterActionSpec.ElementClick(SevenButton),
            VerifyAfterPostcondition.WindowAbsent());

        OperationResult result = await RunAsync(driver, request);

        Assert.AreEqual(OperationOutcome.Committed, result.Outcome);
        Assert.IsTrue(result.Evidence.Any(e => e.Kind == VerificationEvidenceKind.ExternalSideEffectObservation && e.Code == "window_absent_observed"));
        Assert.AreEqual(1, driver.Dispatched.Count);
    }

    [TestMethod]
    public async Task WindowTitleAppearanceRequiresAnAbsentBaselineAndStablePresence()
    {
        int listCalls = 0;
        ScriptedDriver driver = new()
        {
            WindowState = () => Calculator("Display is 0", "s1"),
            ListWindowsBehavior = (_, _, _) =>
            {
                listCalls++;
                IReadOnlyList<WindowInfo> baseList = [new WindowInfo(100, 42, string.Empty, "Calculator", new WindowBounds(0, 0, 400, 500), false, true, null)];
                if (listCalls == 1)
                {
                    return Task.FromResult(baseList);
                }

                IReadOnlyList<WindowInfo> withResults =
                [
                    baseList[0],
                    new WindowInfo(200, 42, string.Empty, "Results", new WindowBounds(0, 0, 300, 400), false, true, null)
                ];
                return Task.FromResult(withResults);
            }
        };

        VerifyAfterActionRequest request = new(
            CorrelationId.New(),
            42,
            100,
            VerifyAfterActionSpec.ObserveOnly(),
            VerifyAfterPostcondition.WindowTitleAppears("Results"));

        OperationResult result = await RunWithSettleAsync(driver, request, TimeSpan.FromMilliseconds(250));

        Assert.AreEqual(OperationOutcome.Committed, result.Outcome);
        Assert.IsTrue(result.Evidence.Any(e => e.Kind == VerificationEvidenceKind.ExternalSideEffectObservation && e.Code == "window_title_appeared"));
        Assert.IsTrue(driver.Dispatched.Count == 0, "Observe-only never dispatches.");
        Assert.IsTrue(listCalls >= 3, "The baseline plus two confirming observations must be observed.");
    }

    [TestMethod]
    public async Task WindowTitleDisappearanceRequiresABaselineMatchAndStableAbsence()
    {
        int listCalls = 0;
        ScriptedDriver driver = new()
        {
            WindowState = () => Calculator("Display is 0", "s1"),
            ListWindowsBehavior = (_, _, _) =>
            {
                listCalls++;
                IReadOnlyList<WindowInfo> withResults =
                [
                    new WindowInfo(100, 42, string.Empty, "Calculator", new WindowBounds(0, 0, 400, 500), false, true, null),
                    new WindowInfo(200, 42, string.Empty, "Results", new WindowBounds(0, 0, 300, 400), false, true, null)
                ];
                if (listCalls == 1)
                {
                    return Task.FromResult(withResults);
                }

                IReadOnlyList<WindowInfo> after = [withResults[0]];
                return Task.FromResult(after);
            }
        };

        VerifyAfterActionRequest request = new(
            CorrelationId.New(),
            42,
            100,
            VerifyAfterActionSpec.ObserveOnly(),
            VerifyAfterPostcondition.WindowTitleDisappears("Results"));

        OperationResult result = await RunWithSettleAsync(driver, request, TimeSpan.FromMilliseconds(250));

        Assert.AreEqual(OperationOutcome.Committed, result.Outcome);
        Assert.IsTrue(result.Evidence.Any(e => e.Kind == VerificationEvidenceKind.ExternalSideEffectObservation && e.Code == "window_title_disappeared"));
        Assert.IsTrue(driver.Dispatched.Count == 0);
    }

    [TestMethod]
    public async Task WindowTitleAppearsWhenAlreadyMatchedIsRefusedAtBaseline()
    {
        ScriptedDriver driver = new()
        {
            WindowState = () => Calculator("Display is 0", "s1"),
            ListWindowsBehavior = (_, _, _) => Task.FromResult<IReadOnlyList<WindowInfo>>(
            [
                new WindowInfo(100, 42, string.Empty, "Calculator", new WindowBounds(0, 0, 400, 500), false, true, null),
                new WindowInfo(200, 42, string.Empty, "Results", new WindowBounds(0, 0, 300, 400), false, true, null)
            ])
        };

        VerifyAfterActionRequest request = new(
            CorrelationId.New(),
            42,
            100,
            VerifyAfterActionSpec.ObserveOnly(),
            VerifyAfterPostcondition.WindowTitleAppears("Results"));

        OperationResult result = await RunAsync(driver, request);

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("transition_baseline_violated", result.Refusal!.Code);
    }

    [TestMethod]
    public async Task WindowTitleDisappearsWithoutBaselineMatchIsRefusedAtBaseline()
    {
        ScriptedDriver driver = new()
        {
            WindowState = () => Calculator("Display is 0", "s1"),
            ListWindowsBehavior = (_, _, _) => Task.FromResult<IReadOnlyList<WindowInfo>>(
            [
                new WindowInfo(100, 42, string.Empty, "Calculator", new WindowBounds(0, 0, 400, 500), false, true, null)
            ])
        };

        VerifyAfterActionRequest request = new(
            CorrelationId.New(),
            42,
            100,
            VerifyAfterActionSpec.ObserveOnly(),
            VerifyAfterPostcondition.WindowTitleDisappears("Results"));

        OperationResult result = await RunAsync(driver, request);

        Assert.AreEqual(OperationOutcome.Refused, result.Outcome);
        Assert.AreEqual("transition_baseline_violated", result.Refusal!.Code);
    }

    [TestMethod]
    public async Task SameTitleWindowReplacedByAnotherWindowIsNotDisappearance()
    {
        int listCalls = 0;
        ScriptedDriver driver = new()
        {
            WindowState = () => Calculator("Display is 0", "s1"),
            ListWindowsBehavior = (_, _, _) =>
            {
                listCalls++;
                IReadOnlyList<WindowInfo> baseline =
                [
                    new WindowInfo(100, 42, string.Empty, "Calculator", new WindowBounds(0, 0, 400, 500), false, true, null),
                    new WindowInfo(200, 42, string.Empty, "Results", new WindowBounds(0, 0, 300, 400), false, true, null)
                ];
                if (listCalls == 1)
                {
                    return Task.FromResult(baseline);
                }

                // The baseline Results window (200) is gone but a different
                // window (300) with the same title remains: not a disappearance.
                IReadOnlyList<WindowInfo> replaced =
                [
                    baseline[0],
                    new WindowInfo(300, 42, string.Empty, "Results", new WindowBounds(0, 0, 300, 400), false, true, null)
                ];
                return Task.FromResult(replaced);
            }
        };

        VerifyAfterActionRequest request = new(
            CorrelationId.New(),
            42,
            100,
            VerifyAfterActionSpec.ObserveOnly(),
            VerifyAfterPostcondition.WindowTitleDisappears("Results"));

        OperationResult result = await RunWithSettleAsync(driver, request, TimeSpan.FromMilliseconds(200));

        Assert.AreEqual(OperationOutcome.Indeterminate, result.Outcome, "A same-title window replacement is not a disappearance.");
        Assert.IsFalse(result.Evidence.Any(e => e.Kind == VerificationEvidenceKind.ExternalSideEffectObservation));
    }

    // ---------------------------------------------------------------- evidence timing

    private sealed class TickingClock : IOperationClock
    {
        private long _ticks;

        public DateTimeOffset UtcNow => DateTimeOffset.UnixEpoch + TimeSpan.FromTicks(++_ticks);

        public ValueTask Delay(TimeSpan delay, CancellationToken cancellationToken) =>
            ValueTask.CompletedTask;
    }

    [TestMethod]
    public async Task EveryEvidenceTimestampReflectsItsOwnObservationTime()
    {
        ScriptedDriver driver = new()
        {
            WindowStateAsync = Sequence(
                () => Calculator("Display is 0", "s1"),
                () => Calculator("Display is 7", "s2"))
        };
        driver.SetActionResult(Success());

        OperationResult result = await RunWithSettleAsync(driver, ElementClickRequest(), TimeSpan.FromMilliseconds(50), new TickingClock());

        Assert.AreEqual(OperationOutcome.Committed, result.Outcome);
        Assert.IsTrue(result.Evidence.Count >= 6, "The committed result must carry start, identity, capture, resolve, dispatch, attempts, and observation evidence.");
        for (int index = 1; index < result.Evidence.Count; index++)
        {
            Assert.IsTrue(
                result.Evidence[index].ObservedAtUtc > result.Evidence[index - 1].ObservedAtUtc,
                $"Evidence item {index} must carry a later timestamp than item {index - 1}.");
        }
    }
}
