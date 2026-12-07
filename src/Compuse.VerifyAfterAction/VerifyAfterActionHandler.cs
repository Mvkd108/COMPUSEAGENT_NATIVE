using System.Globalization;
using Compuse.Contracts;
using Compuse.CuaDriver;
using Compuse.Runtime;

namespace Compuse.VerifyAfterAction;

/// <summary>
/// Executes one Windows computer-control action through the Cua Driver adapter,
/// then independently observes the application-owned state afterward. The
/// handler owns the capture→act→verify turn: targets and postconditions are
/// resolved deterministically to fresh element tokens from its own snapshot, the
/// window identity is revalidated from Windows before dispatch and during
/// observation, and a <c>committed</c> result requires an
/// <see cref="VerificationEvidenceKind.ExternalSideEffectObservation"/> of the
/// requested state, never the action tool's success return.
/// </summary>
public sealed class VerifyAfterActionHandler : IOperationHandler<VerifyAfterActionRequest>
{
    private const int SnapshotMaxElements = 2000;
    private const int SnapshotMaxDepth = 25;
    private const double CoordinateSpaceInconsistencyRatio = 1.5;

    private readonly IWindowsComputerDriver _driver;
    private readonly IWindowIdentityProbe _identityProbe;
    private readonly VerifyAfterActionOptions _options;

    public VerifyAfterActionHandler(
        IWindowsComputerDriver driver,
        VerifyAfterActionOptions? options = null,
        IWindowIdentityProbe? identityProbe = null)
    {
        _driver = driver ?? throw new ArgumentNullException(nameof(driver));
        _options = options ?? new VerifyAfterActionOptions();
        _identityProbe = identityProbe ?? WindowsWindowIdentityProbe.Instance;
    }

    public async ValueTask<OperationResult> ExecuteAsync(
        VerifyAfterActionRequest request,
        OperationExecutionContext context,
        CancellationToken cancellationToken)
    {
        ArgumentNullException.ThrowIfNull(request);
        ArgumentNullException.ThrowIfNull(context);

        List<VerificationEvidence> evidence = [];
        DateTimeOffset startedAt = context.Clock.UtcNow;
        evidence.Add(new VerificationEvidence(
            VerificationEvidenceKind.DiagnosticArtifact,
            "verify_after_action_started",
            $"Action {request.Action.Kind} on window {request.Pid}:{request.WindowId} with requested delivery mode {request.DeliveryMode}.",
            startedAt));

        if (cancellationToken.IsCancellationRequested)
        {
            return Refused(context, VerifyAfterActionCode.Cancelled, "The operation was cancelled before dispatch.", evidence, context.Clock.UtcNow);
        }

        try
        {
            _ = await _driver.InitializeAsync(cancellationToken).ConfigureAwait(false);
        }
        catch (OperationCanceledException)
        {
            throw;
        }
        catch (DriverUnavailableException ex)
        {
            return Refused(context, VerifyAfterActionCode.DriverUnavailable, ex.Message, evidence, context.Clock.UtcNow);
        }
        catch (DriverIncompatibleException ex)
        {
            return Refused(context, VerifyAfterActionCode.DriverUnavailable, ex.Message, evidence, context.Clock.UtcNow);
        }
        catch (DriverStartException ex)
        {
            return Failed(context, VerifyAfterActionCode.DriverUnavailable, ex.Message, isTransient: false, evidence, context.Clock.UtcNow);
        }

        WindowStateSnapshot pre;
        try
        {
            pre = await _driver.GetWindowStateAsync(
                request.Pid,
                request.WindowId,
                new WindowStateRequest(maxElements: SnapshotMaxElements, maxDepth: SnapshotMaxDepth),
                cancellationToken).ConfigureAwait(false);
        }
        catch (OperationCanceledException)
        {
            throw;
        }
        catch (DriverProtocolException ex)
        {
            return Refused(context, VerifyAfterActionCode.TargetNotFound, $"The target window could not be observed: {ex.Message}", evidence, context.Clock.UtcNow);
        }
        catch (DriverDisconnectedException ex)
        {
            return Failed(context, VerifyAfterActionCode.DriverError, ex.Message, isTransient: true, evidence, context.Clock.UtcNow);
        }

        string? identityIssue = ValidateWindowIdentity(pre, request.IdentityHint);
        if (identityIssue is not null)
        {
            return Refused(
                context,
                VerifyAfterActionCode.StaleIdentity,
                $"The observed window does not match the requested window identity ({identityIssue}); refusing before dispatch.",
                evidence,
                context.Clock.UtcNow);
        }

        WindowIdentityEvidence? baselineIdentity = await ProbeIdentityAsync(request.Pid, request.WindowId, cancellationToken);
        AddIdentityEvidence(evidence, baselineIdentity, context.Clock.UtcNow);
        if (baselineIdentity is not null && baselineIdentity.OwnerPid is uint ownerPid && ownerPid != request.Pid)
        {
            return Refused(
                context,
                VerifyAfterActionCode.StaleIdentity,
                $"Window {request.WindowId} is owned by process {ownerPid}, not the requested process {request.Pid}; refusing before dispatch.",
                evidence,
                context.Clock.UtcNow);
        }

        bool dispatched = request.Action.Kind != VerifyAfterActionKind.ObserveOnly;
        if (dispatched && string.IsNullOrWhiteSpace(pre.AppName) && request.IdentityHint is null)
        {
            // A mutating request must be bound to an application identity: the
            // independently captured app name or an explicit caller constraint.
            // Raw PID+HWND alone is never sufficient to mutate a window.
            return Refused(
                context,
                VerifyAfterActionCode.IdentityUnavailable,
                "The window exposes no application identity (no app name in the capture and no --app-name/--app-title constraint); refusing a mutating action without an application identity.",
                evidence,
                context.Clock.UtcNow);
        }

        bool preTruncated = IsSnapshotTruncated(pre);
        evidence.Add(new VerificationEvidence(
            VerificationEvidenceKind.DiagnosticArtifact,
            "window_state_captured",
            $"Pre-action snapshot {pre.SnapshotId} captured {pre.Elements.Count.ToString(CultureInfo.InvariantCulture)} elements for window {request.Pid}:{request.WindowId}; truncated={preTruncated}; total={pre.TotalElementCount?.ToString(CultureInfo.InvariantCulture) ?? "unknown"}; app='{pre.AppName}'.",
            context.Clock.UtcNow));

        AccessibilityElementInfo? actionElement = null;
        string? actionTargetIssue = ValidateActionTarget(request, pre, preTruncated, ref actionElement);
        if (actionTargetIssue is not null)
        {
            return Refused(context, actionTargetIssue, $"The action target could not be resolved in window {request.Pid}:{request.WindowId}.", evidence, context.Clock.UtcNow);
        }

        if (actionElement is not null)
        {
            evidence.Add(new VerificationEvidence(
                VerificationEvidenceKind.DiagnosticArtifact,
                "action_target_resolved",
                $"Action target resolved uniquely to element {actionElement.ElementIndex} (role='{actionElement.Role}', label='{actionElement.Label}', automationId='{actionElement.AutomationId}').",
                context.Clock.UtcNow));
        }

        string? transitionIssue = await ValidateTransitionBaselineAsync(request, pre, preTruncated, cancellationToken);
        if (transitionIssue is not null)
        {
            string message = transitionIssue == VerifyAfterActionCode.TransitionBaselineViolated
                ? "The requested transition is already satisfied before the action; a pre-existing state is never reported as having appeared or disappeared because of the action."
                : "The transition baseline could not be established reliably before dispatch.";
            return Refused(context, transitionIssue, message, evidence, context.Clock.UtcNow);
        }

        string? postconditionIssue = ValidatePostconditionBeforeDispatch(request, pre, preTruncated);
        if (postconditionIssue is not null)
        {
            string message = postconditionIssue == VerifyAfterActionCode.AmbiguousTarget
                ? $"The postcondition element is ambiguous in window {request.Pid}:{request.WindowId}; refusing before dispatch."
                : $"The postcondition element is not reliably observable in window {request.Pid}:{request.WindowId}.";
            return Refused(context, postconditionIssue, message, evidence, context.Clock.UtcNow);
        }

        string? coordinateIssue = ValidateCoordinates(request, pre, evidence, context.Clock.UtcNow);
        if (coordinateIssue is not null)
        {
            string message = coordinateIssue == VerifyAfterActionCode.CoordinatesOutOfBounds
                ? $"The coordinate click ({request.Action.X},{request.Action.Y}) falls outside the captured window screenshot {DescribeScreenshot(pre)}."
                : "The captured window screenshot has no reliable dimensions to validate the coordinate click against.";
            return Refused(context, coordinateIssue, message, evidence, context.Clock.UtcNow);
        }

        if (cancellationToken.IsCancellationRequested)
        {
            return Refused(context, VerifyAfterActionCode.Cancelled, "The operation was cancelled before dispatch.", evidence, context.Clock.UtcNow);
        }

        if (dispatched)
        {
            string? identityFailure = await RevalidateIdentityBeforeDispatchAsync(request, baselineIdentity, cancellationToken);
            if (identityFailure is not null)
            {
                return Refused(
                    context,
                    VerifyAfterActionCode.StaleIdentity,
                    $"The target window identity changed before dispatch ({identityFailure}); refusing without dispatching.",
                    evidence,
                    context.Clock.UtcNow);
            }
        }

        DriverActionResult? actionResult = null;
        if (dispatched)
        {
            try
            {
                actionResult = await DispatchAsync(request, actionElement!, cancellationToken).ConfigureAwait(false);
            }
            catch (OperationCanceledException)
            {
                throw;
            }
            catch (DriverProtocolException ex)
            {
                return Failed(context, VerifyAfterActionCode.DriverError, ex.Message, isTransient: false, evidence, context.Clock.UtcNow);
            }
            catch (DriverDisconnectedException ex)
            {
                return Failed(context, VerifyAfterActionCode.DriverError, ex.Message, isTransient: true, evidence, context.Clock.UtcNow);
            }

            OperationResult? refusal = MapActionResult(request, actionResult, context, evidence);
            if (refusal is not null)
            {
                return refusal;
            }
        }

        bool dispatchMayHaveOccurred = dispatched && actionResult?.Status == DriverActionStatus.Succeeded;

        return await SettleAndVerifyAsync(
            request,
            context,
            evidence,
            baselineIdentity,
            dispatchMayHaveOccurred,
            cancellationToken).ConfigureAwait(false);
    }

    private static bool IsSnapshotTruncated(WindowStateSnapshot snapshot)
    {
        ArgumentNullException.ThrowIfNull(snapshot);

        if (snapshot.TotalElementCount is int total && total > snapshot.Elements.Count)
        {
            return true;
        }

        if (snapshot.Elements.Count >= SnapshotMaxElements)
        {
            return true;
        }

        foreach (AccessibilityElementInfo element in snapshot.Elements)
        {
            if (element.Depth >= SnapshotMaxDepth)
            {
                return true;
            }
        }

        if (snapshot.CaptureCoverage is string coverage)
        {
            foreach (string token in new[] { "partial", "trunc", "incomplete", "limit" })
            {
                if (coverage.Contains(token, StringComparison.OrdinalIgnoreCase))
                {
                    return true;
                }
            }
        }

        return false;
    }

    private static ElementResolution Resolve(WindowStateSnapshot snapshot, ElementReference reference)
    {
        AccessibilityElementInfo? match = null;
        int count = 0;
        foreach (AccessibilityElementInfo element in snapshot.Elements)
        {
            if (!reference.Matches(element))
            {
                continue;
            }

            count++;
            match = element;
        }

        return count switch
        {
            0 => ElementResolution.NotFound(),
            1 => ElementResolution.Found(match!),
            _ => ElementResolution.Ambiguous(count)
        };
    }

    private static string? ValidateActionTarget(
        VerifyAfterActionRequest request,
        WindowStateSnapshot pre,
        bool preTruncated,
        ref AccessibilityElementInfo? actionElement)
    {
        bool needsElement = request.Action.Kind is VerifyAfterActionKind.ElementClick
            or VerifyAfterActionKind.SetValue
            or VerifyAfterActionKind.TypeText
            or VerifyAfterActionKind.PressKey
            or VerifyAfterActionKind.Hotkey;
        if (!needsElement)
        {
            return null;
        }

        if (preTruncated)
        {
            return VerifyAfterActionCode.SnapshotIncomplete;
        }

        ElementResolution resolution = Resolve(pre, request.Action.Target!);
        if (resolution.Kind == ElementResolutionKind.Found)
        {
            actionElement = resolution.Element;
            return null;
        }

        return resolution.Kind switch
        {
            ElementResolutionKind.NotFound => VerifyAfterActionCode.TargetNotFound,
            ElementResolutionKind.Ambiguous => VerifyAfterActionCode.AmbiguousTarget,
            _ => VerifyAfterActionCode.SnapshotIncomplete
        };
    }

    private async Task<string?> ValidateTransitionBaselineAsync(
        VerifyAfterActionRequest request,
        WindowStateSnapshot pre,
        bool preTruncated,
        CancellationToken cancellationToken)
    {
        VerifyAfterPostcondition postcondition = request.Postcondition;
        if (!postcondition.IsTransition)
        {
            return null;
        }

        switch (postcondition.Kind)
        {
            case VerifyAfterPostconditionKind.WindowAbsent:
                return null;

            case VerifyAfterPostconditionKind.ElementAppears:
                if (preTruncated)
                {
                    return VerifyAfterActionCode.SnapshotIncomplete;
                }

                return ValidateElementTransitionBaseline(pre, postcondition.Reference!, present: false);

            case VerifyAfterPostconditionKind.ElementDisappears:
                if (preTruncated)
                {
                    return VerifyAfterActionCode.SnapshotIncomplete;
                }

                return ValidateElementTransitionBaseline(pre, postcondition.Reference!, present: true);

            case VerifyAfterPostconditionKind.WindowTitleAppears:
                return await ValidateWindowTitleBaselineAsync(request.Postcondition, request.Pid, expectedPresent: false, cancellationToken);

            case VerifyAfterPostconditionKind.WindowTitleDisappears:
                return await ValidateWindowTitleBaselineAsync(request.Postcondition, request.Pid, expectedPresent: true, cancellationToken);

            default:
                return null;
        }
    }

    private static string? ValidateElementTransitionBaseline(
        WindowStateSnapshot pre,
        ElementReference reference,
        bool present)
    {
        ElementResolution resolution = Resolve(pre, reference);
        return resolution.Kind switch
        {
            ElementResolutionKind.Ambiguous => VerifyAfterActionCode.AmbiguousTarget,
            ElementResolutionKind.Incomplete => VerifyAfterActionCode.SnapshotIncomplete,
            ElementResolutionKind.Found when !present => VerifyAfterActionCode.TransitionBaselineViolated,
            ElementResolutionKind.NotFound when present => VerifyAfterActionCode.TransitionBaselineViolated,
            _ => null
        };
    }

    private async Task<string?> ValidateWindowTitleBaselineAsync(
        VerifyAfterPostcondition postcondition,
        uint pid,
        bool expectedPresent,
        CancellationToken cancellationToken)
    {
        IReadOnlyList<WindowInfo> windows;
        try
        {
            windows = await _driver.ListWindowsAsync(pid, cancellationToken: cancellationToken).ConfigureAwait(false);
        }
        catch (Exception ex) when (ex is DriverProtocolException or DriverDisconnectedException)
        {
            return VerifyAfterActionCode.SnapshotIncomplete;
        }

        bool anyMatch = windows.Any(w => w.Title.Contains(postcondition.ExpectedText!, StringComparison.OrdinalIgnoreCase));
        return anyMatch == expectedPresent ? null : VerifyAfterActionCode.TransitionBaselineViolated;
    }

    private static string? ValidatePostconditionBeforeDispatch(
        VerifyAfterActionRequest request,
        WindowStateSnapshot pre,
        bool preTruncated)
    {
        VerifyAfterPostcondition postcondition = request.Postcondition;
        if (!postcondition.IsElementBased || postcondition.IsTransition)
        {
            return null;
        }

        if (preTruncated)
        {
            return VerifyAfterActionCode.SnapshotIncomplete;
        }

        ElementResolution resolution = Resolve(pre, postcondition.Reference!);
        switch (resolution.Kind)
        {
            case ElementResolutionKind.Found:
                return null;
            case ElementResolutionKind.Ambiguous:
                return VerifyAfterActionCode.AmbiguousTarget;
            case ElementResolutionKind.Incomplete:
                return VerifyAfterActionCode.SnapshotIncomplete;
            default:
                // Zero matches: state postconditions require the element to exist
                // before the action; desired-state presence/absence may start in
                // either state.
                return postcondition.Kind is VerifyAfterPostconditionKind.ValueEquals
                    or VerifyAfterPostconditionKind.LabelContains
                    or VerifyAfterPostconditionKind.Enabled
                    or VerifyAfterPostconditionKind.Selected
                    ? VerifyAfterActionCode.PostconditionTargetMissing
                    : null;
        }
    }

    private static string? ValidateCoordinates(
        VerifyAfterActionRequest request,
        WindowStateSnapshot pre,
        List<VerificationEvidence> evidence,
        DateTimeOffset now)
    {
        if (request.Action.Kind != VerifyAfterActionKind.CoordinateClick)
        {
            return null;
        }

        ScreenCaptureInfo? screenshot = pre.Screenshot;
        if (screenshot is null
            || screenshot.Width is not int width
            || screenshot.Height is not int height
            || width <= 0
            || height <= 0)
        {
            return VerifyAfterActionCode.CoordinatesUnavailable;
        }

        if (pre.WindowBounds is WindowBounds bounds && bounds.Width > 0 && bounds.Height > 0)
        {
            double scaleX = (double)width / bounds.Width;
            double scaleY = (double)height / bounds.Height;
            double min = Math.Min(scaleX, scaleY);
            double max = Math.Max(scaleX, scaleY);
            if (max > min * CoordinateSpaceInconsistencyRatio)
            {
                return VerifyAfterActionCode.CoordinatesUnavailable;
            }
        }

        int x = request.Action.X!.Value;
        int y = request.Action.Y!.Value;
        if (x < 0 || y < 0 || x >= width || y >= height)
        {
            return VerifyAfterActionCode.CoordinatesOutOfBounds;
        }

        string scale = DescribeScaleFactors(pre);
        evidence.Add(new VerificationEvidence(
            VerificationEvidenceKind.DiagnosticArtifact,
            "coordinates_validated",
            $"Coordinate click ({x},{y}) validated in window-local screenshot space {width}x{height} of snapshot {pre.SnapshotId}; {scale}.",
            now));
        return null;
    }

    private static string DescribeScreenshot(WindowStateSnapshot pre) =>
        pre.Screenshot is { Width: int w, Height: int h }
            ? $"{w}x{h}"
            : "unknown dimensions";

    private static string DescribeScaleFactors(WindowStateSnapshot pre)
    {
        if (pre.Screenshot is not { Width: int sw, Height: int sh })
        {
            return "scale factors unavailable";
        }

        if (pre.WindowBounds is not WindowBounds bounds || bounds.Width <= 0 || bounds.Height <= 0)
        {
            return "screenshot space only (window bounds unavailable)";
        }

        return $"independent scale x={((double)sw / bounds.Width).ToString("0.###", CultureInfo.InvariantCulture)}, y={((double)sh / bounds.Height).ToString("0.###", CultureInfo.InvariantCulture)}";
    }

    private async Task<string?> RevalidateIdentityBeforeDispatchAsync(
        VerifyAfterActionRequest request,
        WindowIdentityEvidence? baseline,
        CancellationToken cancellationToken)
    {
        if (baseline is not null)
        {
            string? probeIssue = await RevalidateIdentityProbeAsync(request.Pid, request.WindowId, baseline, cancellationToken);
            if (probeIssue is not null)
            {
                return probeIssue;
            }
        }

        IReadOnlyList<WindowInfo> windows;
        try
        {
            windows = await _driver.ListWindowsAsync(request.Pid, cancellationToken: cancellationToken).ConfigureAwait(false);
        }
        catch (Exception ex) when (ex is DriverProtocolException or DriverDisconnectedException)
        {
            return $"the window list could not be re-read ({ex.Message})";
        }

        WindowInfo? window = null;
        foreach (WindowInfo candidate in windows)
        {
            if (candidate.WindowId == request.WindowId)
            {
                window = candidate;
                break;
            }
        }

        if (window is null)
        {
            return $"window {request.WindowId} no longer belongs to process {request.Pid}";
        }

        return null;
    }

    private async Task<string?> RevalidateIdentityProbeAsync(
        uint pid,
        ulong windowId,
        WindowIdentityEvidence baseline,
        CancellationToken cancellationToken)
    {
        WindowIdentityEvidence? current = await ProbeIdentityAsync(pid, windowId, cancellationToken);
        bool? same = _identityProbe.IsSameWindow(baseline, current);
        if (same == false)
        {
            return current is null
                ? "the window identity is no longer observable"
                : "the window identity changed";
        }

        return null;
    }

    private async Task<WindowIdentityEvidence?> ProbeIdentityAsync(
        uint pid,
        ulong windowId,
        CancellationToken cancellationToken)
    {
        try
        {
            return await _identityProbe.ProbeAsync(pid, windowId, cancellationToken).ConfigureAwait(false);
        }
        catch (OperationCanceledException)
        {
            throw;
        }
        catch (Exception)
        {
            // A probe fault is treated as unavailable identity evidence; the
            // caller fails closed when a strong baseline cannot be revalidated.
            return null;
        }
    }

    private static void AddIdentityEvidence(
        List<VerificationEvidence> evidence,
        WindowIdentityEvidence? baseline,
        DateTimeOffset now)
    {
        if (baseline is null)
        {
            evidence.Add(new VerificationEvidence(
                VerificationEvidenceKind.DiagnosticArtifact,
                "window_identity_captured",
                "Windows identity evidence is unavailable for this window; identity is limited to the captured app name and driver ownership checks.",
                now));
            return;
        }

        evidence.Add(new VerificationEvidence(
            VerificationEvidenceKind.DiagnosticArtifact,
            "window_identity_captured",
            $"Windows identity evidence captured: process-owner={baseline.OwnerPid is not null}; process-instance={baseline.ProcessCreationTimeUtc is not null}; executable={!string.IsNullOrWhiteSpace(baseline.ExecutablePath)}; uia-runtime-id={!string.IsNullOrWhiteSpace(baseline.UiaRuntimeIdKey)}.",
            now));
    }

    private Task<DriverActionResult> DispatchAsync(
        VerifyAfterActionRequest request,
        AccessibilityElementInfo actionElement,
        CancellationToken cancellationToken)
    {
        switch (request.Action.Kind)
        {
            case VerifyAfterActionKind.ElementClick:
            case VerifyAfterActionKind.SetValue:
            case VerifyAfterActionKind.TypeText:
            case VerifyAfterActionKind.PressKey:
            case VerifyAfterActionKind.Hotkey:
                ElementTarget target = new(
                    request.Pid,
                    request.WindowId,
                    actionElement.ElementIndex,
                    elementToken: actionElement.ElementToken);
                return request.Action.Kind switch
                {
                    VerifyAfterActionKind.ElementClick => _driver.ClickAsync(
                        new ClickRequest(request.Pid, elementTarget: target, deliveryMode: request.DeliveryMode),
                        cancellationToken),
                    VerifyAfterActionKind.SetValue => _driver.SetValueAsync(target, request.Action.Text!, cancellationToken),
                    VerifyAfterActionKind.TypeText => _driver.TypeTextAsync(
                        new TypeTextRequest(request.Pid, request.Action.Text!, target),
                        cancellationToken),
                    VerifyAfterActionKind.PressKey => _driver.PressKeyAsync(
                        new KeyRequest(request.Pid, request.Action.Key!, target),
                        cancellationToken),
                    _ => _driver.HotkeyAsync(
                        new HotkeyRequest(request.Pid, request.Action.Keys, target),
                        cancellationToken)
                };

            case VerifyAfterActionKind.CoordinateClick:
                return _driver.ClickAsync(
                    new ClickRequest(
                        request.Pid,
                        x: request.Action.X,
                        y: request.Action.Y,
                        deliveryMode: request.DeliveryMode,
                        windowId: request.WindowId),
                    cancellationToken);

            case VerifyAfterActionKind.Scroll:
                return _driver.ScrollAsync(
                    new ScrollRequest(
                        request.Pid,
                        request.WindowId,
                        request.Action.ScrollDirection!.Value,
                        request.Action.ScrollStep!.Value,
                        request.Action.ScrollAmount),
                    cancellationToken);

            default:
                throw new InvalidOperationException($"Action kind {request.Action.Kind} performs no dispatch.");
        }
    }

    private async Task<OperationResult> SettleAndVerifyAsync(
        VerifyAfterActionRequest request,
        OperationExecutionContext context,
        List<VerificationEvidence> evidence,
        WindowIdentityEvidence? baselineIdentity,
        bool dispatchMayHaveOccurred,
        CancellationToken cancellationToken)
    {
        VerifyAfterPostcondition postcondition = request.Postcondition;
        bool transition = postcondition.IsTransition;
        bool observesTargetSnapshot = postcondition.IsElementBased
            && postcondition.Kind != VerifyAfterPostconditionKind.WindowAbsent;

        int attempts = 0;
        int consecutiveTransitioned = 0;
        ObservationVerdict last = ObservationVerdict.None;
        string? lastReason = null;

        DateTimeOffset now = context.Clock.UtcNow;
        DateTimeOffset loopDeadline = now + _options.SettleTimeout;
        if (loopDeadline > context.EffectiveDeadlineUtc)
        {
            loopDeadline = context.EffectiveDeadlineUtc;
        }

        while (true)
        {
            now = context.Clock.UtcNow;
            if (now >= context.EffectiveDeadlineUtc || now >= loopDeadline)
            {
                break;
            }

            if (observesTargetSnapshot && baselineIdentity is not null)
            {
                string? probeIssue = await RevalidateIdentityProbeAsync(request.Pid, request.WindowId, baselineIdentity, cancellationToken);
                if (probeIssue is not null)
                {
                    return TerminalIdentityAfterObservation(
                        context,
                        evidence,
                        dispatchMayHaveOccurred,
                        probeIssue,
                        attempts,
                        context.Clock.UtcNow);
                }
            }

            Observation observation;
            try
            {
                observation = await ObserveAsync(request, cancellationToken).ConfigureAwait(false);
            }
            catch (OperationCanceledException)
            {
                throw;
            }

            attempts++;
            switch (observation.Kind)
            {
                case ObservationKind.WindowGone:
                    if (postcondition.Kind == VerifyAfterPostconditionKind.WindowAbsent)
                    {
                        return Committed(
                            context,
                            evidence,
                            "window_absent_observed",
                            $"The target window disappeared after action {request.Action.Kind}.",
                            attempts,
                            context.Clock.UtcNow);
                    }

                    if (dispatchMayHaveOccurred)
                    {
                        return Indeterminate(
                            context,
                            VerifyAfterActionCode.VerificationUnavailable,
                            $"The target window exited and could not be re-observed after the action: {observation.Reason}",
                            evidence,
                            attempts,
                            last,
                            context.Clock.UtcNow);
                    }

                    return Refused(
                        context,
                        VerifyAfterActionCode.TargetExited,
                        $"The target window exited before the action could be observed: {observation.Reason}",
                        evidence,
                        context.Clock.UtcNow);

                case ObservationKind.Unavailable:
                    last = ObservationVerdict.Unavailable;
                    lastReason = observation.Reason;
                    consecutiveTransitioned = 0;
                    break;

                case ObservationKind.WindowList:
                    if (transition)
                    {
                        ObservationVerdict windowVerdict = EvaluateWindowTitles(postcondition, observation.Windows!);
                        if (windowVerdict == ObservationVerdict.Proven)
                        {
                            consecutiveTransitioned++;
                            last = ObservationVerdict.Proven;
                            lastReason = $"the transitioned window state was observed {consecutiveTransitioned} consecutive time(s)";
                            if (consecutiveTransitioned >= _options.TransitionConfirmationCount)
                            {
                                return Committed(
                                    context,
                                    evidence,
                                    EvidenceCodeFor(postcondition),
                                    $"Window transition proven after action {request.Action.Kind}: {Describe(postcondition)}.",
                                    attempts,
                                    context.Clock.UtcNow);
                            }
                        }
                        else
                        {
                            consecutiveTransitioned = 0;
                            last = windowVerdict;
                            lastReason = windowVerdict == ObservationVerdict.Contradicted
                                ? $"no window title matched '{postcondition.ExpectedText}' as required"
                                : "the window list could not be read";
                        }

                        break;
                    }

                    last = ObservationVerdict.Unavailable;
                    lastReason = "a window-list observation does not apply to this postcondition";
                    break;

                case ObservationKind.Snapshot:
                    if (observation.IdentityIssue is not null)
                    {
                        return TerminalIdentityAfterObservation(
                            context,
                            evidence,
                            dispatchMayHaveOccurred,
                            observation.IdentityIssue,
                            attempts,
                            context.Clock.UtcNow);
                    }

                    if (postcondition.Kind == VerifyAfterPostconditionKind.WindowAbsent)
                    {
                        last = ObservationVerdict.Contradicted;
                        lastReason = "the target window is still present";
                        consecutiveTransitioned = 0;
                        break;
                    }

                    if (observation.Truncated)
                    {
                        last = ObservationVerdict.Unavailable;
                        lastReason = "the re-observed snapshot was truncated";
                        consecutiveTransitioned = 0;
                        break;
                    }

                    ElementResolution resolution = Resolve(observation.Snapshot!, postcondition.Reference!);
                    if (transition)
                    {
                        ObservationVerdict verdict = EvaluateElementTransition(postcondition, resolution);
                        if (verdict == ObservationVerdict.Proven)
                        {
                            consecutiveTransitioned++;
                            last = ObservationVerdict.Proven;
                            lastReason = $"the transitioned element state was observed {consecutiveTransitioned} consecutive time(s)";
                            if (consecutiveTransitioned >= _options.TransitionConfirmationCount)
                            {
                                return Committed(
                                    context,
                                    evidence,
                                    EvidenceCodeFor(postcondition),
                                    $"Transition proven after action {request.Action.Kind}: {Describe(postcondition)}.",
                                    attempts,
                                    context.Clock.UtcNow);
                            }
                        }
                        else
                        {
                            consecutiveTransitioned = 0;
                            last = verdict;
                            lastReason = verdict == ObservationVerdict.Contradicted
                                ? "the transitioned state was not observed in the re-observed snapshot"
                                : "the re-observed snapshot could not establish the transitioned state";
                        }

                        break;
                    }

                    switch (resolution.Kind)
                    {
                        case ElementResolutionKind.Ambiguous:
                            last = ObservationVerdict.Unavailable;
                            lastReason = "the postcondition element was ambiguous in the re-observed snapshot";
                            break;

                        case ElementResolutionKind.Incomplete:
                            last = ObservationVerdict.Unavailable;
                            lastReason = "the re-observed snapshot was too incomplete to resolve the postcondition element";
                            break;

                        case ElementResolutionKind.NotFound:
                            if (postcondition.Kind == VerifyAfterPostconditionKind.Absent)
                            {
                                return Committed(
                                    context,
                                    evidence,
                                    "element_absent_observed",
                                    $"The postcondition element is absent after action {request.Action.Kind}.",
                                    attempts,
                                    context.Clock.UtcNow);
                            }

                            last = ObservationVerdict.Unavailable;
                            lastReason = "the postcondition element is not yet present in the re-observed snapshot";
                            break;

                        default:
                            if (postcondition.Kind == VerifyAfterPostconditionKind.Present)
                            {
                                return Committed(
                                    context,
                                    evidence,
                                    "element_present_observed",
                                    $"The postcondition element is present after action {request.Action.Kind}.",
                                    attempts,
                                    context.Clock.UtcNow);
                            }

                            bool proven = Evaluate(postcondition, resolution.Element!);
                            if (proven)
                            {
                                return Committed(
                                    context,
                                    evidence,
                                    EvidenceCodeFor(postcondition),
                                    $"Postcondition proven: {Describe(postcondition)} in window {request.Pid}:{request.WindowId} after action {request.Action.Kind}.",
                                    attempts,
                                    context.Clock.UtcNow);
                            }

                            last = ObservationVerdict.Contradicted;
                            lastReason = "the postcondition was not satisfied in the re-observed snapshot";
                            break;
                    }

                    break;
            }

            TimeSpan remaining = loopDeadline - context.Clock.UtcNow;
            if (remaining <= TimeSpan.Zero)
            {
                break;
            }

            TimeSpan delay = remaining < _options.PollInterval ? remaining : _options.PollInterval;
            try
            {
                await context.Clock.Delay(delay, cancellationToken).ConfigureAwait(false);
            }
            catch (OperationCanceledException)
            {
                break;
            }
        }

        // The settle window elapsed without proof. The driver success return is
        // diagnostic evidence only and can never establish commitment.
        string code = last == ObservationVerdict.Contradicted
            ? VerifyAfterActionCode.VerificationFailed
            : VerifyAfterActionCode.VerificationUnavailable;
        string reason = lastReason ?? "the settle window elapsed before the requested state could be proven";
        return Indeterminate(
            context,
            code,
            reason,
            evidence,
            attempts,
            last,
            context.Clock.UtcNow);
    }

    private static OperationResult TerminalIdentityAfterObservation(
        OperationExecutionContext context,
        List<VerificationEvidence> evidence,
        bool dispatchMayHaveOccurred,
        string issue,
        int attempts,
        DateTimeOffset now)
    {
        if (dispatchMayHaveOccurred)
        {
            return Indeterminate(
                context,
                VerifyAfterActionCode.VerificationUnavailable,
                $"The observed window no longer matches the captured identity ({issue}) after the action.",
                evidence,
                attempts,
                ObservationVerdict.Unavailable,
                now);
        }

        return Refused(
            context,
            VerifyAfterActionCode.StaleIdentity,
            $"The observed window no longer matches the captured identity ({issue}).",
            evidence,
            now);
    }

    private static ObservationVerdict EvaluateElementTransition(
        VerifyAfterPostcondition postcondition,
        ElementResolution resolution)
    {
        switch (resolution.Kind)
        {
            case ElementResolutionKind.Ambiguous:
            case ElementResolutionKind.Incomplete:
                return ObservationVerdict.Unavailable;
            case ElementResolutionKind.NotFound:
                return postcondition.Kind == VerifyAfterPostconditionKind.ElementDisappears
                    ? ObservationVerdict.Proven
                    : ObservationVerdict.Unavailable;
            default:
                return postcondition.Kind == VerifyAfterPostconditionKind.ElementAppears
                    ? ObservationVerdict.Proven
                    : ObservationVerdict.Contradicted;
        }
    }

    private async Task<Observation> ObserveAsync(
        VerifyAfterActionRequest request,
        CancellationToken cancellationToken)
    {
        if (request.Postcondition.Kind is VerifyAfterPostconditionKind.WindowTitleAppears
            or VerifyAfterPostconditionKind.WindowTitleDisappears)
        {
            IReadOnlyList<WindowInfo> windows = await _driver.ListWindowsAsync(request.Pid, cancellationToken: cancellationToken).ConfigureAwait(false);
            return new Observation(ObservationKind.WindowList, Snapshot: null, Windows: windows, IdentityIssue: null, Truncated: false, Reason: null);
        }

        WindowStateSnapshot snapshot;
        try
        {
            snapshot = await _driver.GetWindowStateAsync(
                request.Pid,
                request.WindowId,
                new WindowStateRequest(maxElements: SnapshotMaxElements, maxDepth: SnapshotMaxDepth),
                cancellationToken).ConfigureAwait(false);
        }
        catch (DriverProtocolException ex)
        {
            return new Observation(ObservationKind.WindowGone, Snapshot: null, Windows: null, IdentityIssue: null, Truncated: false, Reason: ex.Message);
        }
        catch (DriverDisconnectedException ex)
        {
            return new Observation(ObservationKind.Unavailable, Snapshot: null, Windows: null, IdentityIssue: null, Truncated: false, Reason: ex.Message);
        }

        string? identityIssue = ValidateWindowIdentity(snapshot, request.IdentityHint);
        return new Observation(
            ObservationKind.Snapshot,
            Snapshot: snapshot,
            Windows: null,
            IdentityIssue: identityIssue,
            Truncated: IsSnapshotTruncated(snapshot),
            Reason: null);
    }

    private static string? ValidateWindowIdentity(WindowStateSnapshot snapshot, WindowIdentityHint? hint)
    {
        // Title and bounds are never part of identity: a legitimate title or
        // bounds change must not look like window replacement. Only the app
        // identity and the caller's explicit constraints are checked here; the
        // durable OS-level identity comes from the identity probe.
        if (hint?.AppName is string expectedApp
            && !string.IsNullOrWhiteSpace(snapshot.AppName)
            && !string.Equals(snapshot.AppName, expectedApp, StringComparison.OrdinalIgnoreCase))
        {
            return $"application '{snapshot.AppName}' instead of the requested '{expectedApp}'";
        }

        if (hint?.TitleContains is string expectedTitle
            && !snapshot.WindowTitle.Contains(expectedTitle, StringComparison.OrdinalIgnoreCase))
        {
            return $"window title '{snapshot.WindowTitle}' does not contain '{expectedTitle}'";
        }

        return null;
    }

    private static ObservationVerdict EvaluateWindowTitles(VerifyAfterPostcondition postcondition, IReadOnlyList<WindowInfo> windows)
    {
        bool anyMatch = false;
        foreach (WindowInfo window in windows)
        {
            if (window.Title.Contains(postcondition.ExpectedText!, StringComparison.OrdinalIgnoreCase))
            {
                anyMatch = true;
                break;
            }
        }

        return postcondition.Kind switch
        {
            VerifyAfterPostconditionKind.WindowTitleAppears => anyMatch ? ObservationVerdict.Proven : ObservationVerdict.Contradicted,
            VerifyAfterPostconditionKind.WindowTitleDisappears => anyMatch ? ObservationVerdict.Contradicted : ObservationVerdict.Proven,
            _ => ObservationVerdict.Unavailable
        };
    }

    private static bool Evaluate(VerifyAfterPostcondition postcondition, AccessibilityElementInfo element)
    {
        ArgumentNullException.ThrowIfNull(element);

        return postcondition.Kind switch
        {
            VerifyAfterPostconditionKind.ValueEquals => string.Equals(
                element.Value,
                postcondition.ExpectedText,
                StringComparison.Ordinal),
            VerifyAfterPostconditionKind.LabelContains => element.Label is not null
                && element.Label.Contains(postcondition.ExpectedText!, StringComparison.OrdinalIgnoreCase),
            VerifyAfterPostconditionKind.Enabled => element.Enabled == postcondition.ExpectedBool,
            VerifyAfterPostconditionKind.Selected => element.Selected == postcondition.ExpectedBool,
            _ => false
        };
    }

    private static OperationResult? MapActionResult(
        VerifyAfterActionRequest request,
        DriverActionResult actionResult,
        OperationExecutionContext context,
        List<VerificationEvidence> evidence)
    {
        DateTimeOffset now = context.Clock.UtcNow;
        if (actionResult.Status == DriverActionStatus.Refused)
        {
            string message = SafeMessage(actionResult.Message, "The driver refused the action.");
            string code = actionResult.Code ?? VerifyAfterActionCode.DriverError;
            evidence.Add(new VerificationEvidence(VerificationEvidenceKind.DiagnosticArtifact, code, message, now));
            return OperationResult.Refused(context.CorrelationId, new RefusalInfo(code, message), evidence);
        }

        if (actionResult.Status == DriverActionStatus.Failed)
        {
            string message = SafeMessage(actionResult.Message, "The driver action failed.");
            string code = actionResult.Code ?? VerifyAfterActionCode.DriverError;
            evidence.Add(new VerificationEvidence(VerificationEvidenceKind.DiagnosticArtifact, code, message, now));
            return OperationResult.Failed(context.CorrelationId, new FailureInfo(code, message, isTransient: false), evidence);
        }

        evidence.Add(new VerificationEvidence(
            VerificationEvidenceKind.OsApiReturn,
            "cua_action_succeeded",
            $"Action {request.Action.Kind} dispatch returned success; requested={request.DeliveryMode}; route={actionResult.Route}; actual={actionResult.DeliveryMode}; effect={actionResult.Effect}; dispatchMayHaveOccurred={actionResult.DispatchMayHaveOccurred}.",
            now));

        if (actionResult.StructuredJson is not null)
        {
            evidence.Add(new VerificationEvidence(
                VerificationEvidenceKind.DiagnosticArtifact,
                "cua_action_payload",
                "The driver's structured action payload is diagnostic evidence only and cannot establish commitment.",
                context.Clock.UtcNow));
        }

        return null;
    }

    private static string EvidenceCodeFor(VerifyAfterPostcondition postcondition) =>
        postcondition.Kind switch
        {
            VerifyAfterPostconditionKind.ValueEquals => "element_value_observed",
            VerifyAfterPostconditionKind.LabelContains => "element_label_observed",
            VerifyAfterPostconditionKind.Present => "element_present_observed",
            VerifyAfterPostconditionKind.Absent => "element_absent_observed",
            VerifyAfterPostconditionKind.Enabled => "element_enabled_observed",
            VerifyAfterPostconditionKind.Selected => "element_selected_observed",
            VerifyAfterPostconditionKind.ElementAppears => "element_appeared_observed",
            VerifyAfterPostconditionKind.ElementDisappears => "element_disappeared_observed",
            VerifyAfterPostconditionKind.WindowAbsent => "window_absent_observed",
            VerifyAfterPostconditionKind.WindowTitleAppears => "window_title_appeared",
            VerifyAfterPostconditionKind.WindowTitleDisappears => "window_title_disappeared",
            _ => "state_observed"
        };

    private static string Describe(VerifyAfterPostcondition postcondition)
    {
        if (postcondition.Kind == VerifyAfterPostconditionKind.WindowAbsent)
        {
            return "the target window no longer exists";
        }

        if (postcondition.Kind == VerifyAfterPostconditionKind.WindowTitleAppears)
        {
            return $"a window whose title contains '{postcondition.ExpectedText}' appears";
        }

        if (postcondition.Kind == VerifyAfterPostconditionKind.WindowTitleDisappears)
        {
            return $"no window whose title contains '{postcondition.ExpectedText}' remains";
        }

        string reference = string.Join(
            "/",
            new[]
            {
                postcondition.Reference!.Role is null ? null : $"role={postcondition.Reference.Role}",
                postcondition.Reference.NameContains is null ? null : $"label contains '{postcondition.Reference.NameContains}'",
                postcondition.Reference.LabelEquals is null ? null : $"label='{postcondition.Reference.LabelEquals}'",
                postcondition.Reference.AutomationId is null ? null : $"automationId='{postcondition.Reference.AutomationId}'",
                postcondition.Reference.Index is null ? null : $"index={postcondition.Reference.Index}"
            }.Where(value => value is not null));
        return postcondition.Kind switch
        {
            VerifyAfterPostconditionKind.ValueEquals => $"{reference} has value '{postcondition.ExpectedText}'",
            VerifyAfterPostconditionKind.LabelContains => $"{reference} has label containing '{postcondition.ExpectedText}'",
            VerifyAfterPostconditionKind.Present => $"{reference} is present",
            VerifyAfterPostconditionKind.Absent => $"{reference} is absent",
            VerifyAfterPostconditionKind.Enabled => $"{reference} enabled={postcondition.ExpectedBool}",
            VerifyAfterPostconditionKind.Selected => $"{reference} selected={postcondition.ExpectedBool}",
            VerifyAfterPostconditionKind.ElementAppears => $"{reference} appears",
            VerifyAfterPostconditionKind.ElementDisappears => $"{reference} disappears",
            _ => reference
        };
    }

    private static string SafeMessage(string? message, string fallback) =>
        string.IsNullOrWhiteSpace(message) ? fallback : message;

    private static OperationResult Committed(
        OperationExecutionContext context,
        List<VerificationEvidence> evidence,
        string code,
        string message,
        int attempts,
        DateTimeOffset now)
    {
        List<VerificationEvidence> collected = [.. evidence];
        collected.Add(new VerificationEvidence(
            VerificationEvidenceKind.DiagnosticArtifact,
            "verification_attempts",
            $"The requested state was proven on verification attempt {attempts}.",
            now));
        collected.Add(new VerificationEvidence(
            VerificationEvidenceKind.ExternalSideEffectObservation,
            code,
            message,
            context.Clock.UtcNow));
        return OperationResult.Committed(context.CorrelationId, collected);
    }

    private static OperationResult Refused(
        OperationExecutionContext context,
        string code,
        string message,
        IEnumerable<VerificationEvidence> evidence,
        DateTimeOffset now)
    {
        List<VerificationEvidence> collected = [.. evidence];
        collected.Add(new VerificationEvidence(VerificationEvidenceKind.DiagnosticArtifact, code, message, now));
        return OperationResult.Refused(context.CorrelationId, new RefusalInfo(code, message), collected);
    }

    private static OperationResult Failed(
        OperationExecutionContext context,
        string code,
        string message,
        bool isTransient,
        IEnumerable<VerificationEvidence> evidence,
        DateTimeOffset now)
    {
        List<VerificationEvidence> collected = [.. evidence];
        collected.Add(new VerificationEvidence(VerificationEvidenceKind.DiagnosticArtifact, code, message, now));
        return OperationResult.Failed(context.CorrelationId, new FailureInfo(code, message, isTransient), collected);
    }

    private static OperationResult Indeterminate(
        OperationExecutionContext context,
        string code,
        string message,
        IEnumerable<VerificationEvidence> evidence,
        int attempts,
        ObservationVerdict last,
        DateTimeOffset now)
    {
        List<VerificationEvidence> collected = [.. evidence];
        collected.Add(new VerificationEvidence(
            VerificationEvidenceKind.DiagnosticArtifact,
            "verification_attempts",
            $"Verification made {attempts} observation attempt(s); final observation: {DescribeVerdict(last)}.",
            now));
        collected.Add(new VerificationEvidence(
            VerificationEvidenceKind.DiagnosticArtifact,
            code,
            message,
            context.Clock.UtcNow));
        return OperationResult.Indeterminate(context.CorrelationId, collected);
    }

    private static string DescribeVerdict(ObservationVerdict verdict) =>
        verdict switch
        {
            ObservationVerdict.Contradicted => "contradicted",
            ObservationVerdict.Unavailable => "unavailable/incomplete",
            ObservationVerdict.Proven => "transitioned",
            _ => "none"
        };

    private enum ObservationKind
    {
        Snapshot = 1,
        WindowList = 2,
        WindowGone = 3,
        Unavailable = 4,
    }

    private enum ObservationVerdict
    {
        None = 0,
        Proven = 1,
        Contradicted = 2,
        Unavailable = 3,
    }

    private sealed record Observation(
        ObservationKind Kind,
        WindowStateSnapshot? Snapshot,
        IReadOnlyList<WindowInfo>? Windows,
        string? IdentityIssue,
        bool Truncated,
        string? Reason);
}
