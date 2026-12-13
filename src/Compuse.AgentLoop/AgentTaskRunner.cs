using Compuse.Contracts;
using Compuse.Runtime;
using Compuse.VerifyAfterAction;

namespace Compuse.AgentLoop;

public sealed class AgentTaskRunner
{
    private readonly OperationRuntime _runtime;
    private readonly IOperationClock _clock;
    private readonly IExternalActionGate _externalActionGate;
    private readonly IMcpToolClient _mcpToolClient;
    private readonly TaskCapabilityScope? _capabilityScope;

    public AgentTaskRunner(
        OperationRuntime runtime,
        IOperationClock? clock = null,
        IExternalActionGate? externalActionGate = null,
        IMcpToolClient? mcpToolClient = null,
        TaskCapabilityScope? capabilityScope = null)
    {
        ArgumentNullException.ThrowIfNull(runtime);
        _runtime = runtime;
        _clock = clock ?? new SystemOperationClock();
        _externalActionGate = externalActionGate ?? DenyAllExternalActionGate.Instance;
        _mcpToolClient = mcpToolClient ?? UnavailableMcpToolClient.Instance;
        _capabilityScope = capabilityScope;
    }

    public async Task<AgentTaskReport> ExecuteAsync(
        AgentTaskRequest request,
        CancellationToken cancellationToken)
    {
        ArgumentNullException.ThrowIfNull(request);

        List<VerifiedTraceEntry> trace = new(request.Steps.Count);
        List<VerificationEvidence> evidence = [];

        if (request.Steps.Count > request.MaxSteps)
        {
            OperationResult budgetRefused = OperationResult.Refused(
                request.CorrelationId,
                new RefusalInfo(
                    AgentLoopCode.StepBudgetExceeded,
                    $"Plan has {request.Steps.Count} step(s), exceeding MaxSteps ({request.MaxSteps})."));
            return new AgentTaskReport(budgetRefused, trace);
        }

        bool anyMutationCommitted = false;
        bool isTainted = false;

        for (int index = 0; index < request.Steps.Count; index++)
        {
            AgentTaskReport? halted = await ExecuteStepWithGatesAsync(
                request.CorrelationId,
                index,
                request.Steps[index],
                request.DeadlineUtc,
                evidence,
                trace,
                anyMutationCommitted,
                isTainted,
                cancellationToken).ConfigureAwait(false);

            if (halted is not null)
            {
                return halted;
            }

            if (request.Steps[index].Risk == AgentActionRisk.LocalReadOnly)
            {
                isTainted = true;
            }
            else
            {
                anyMutationCommitted = true;
            }
        }

        if (!evidence.Any(static item => item.Kind == VerificationEvidenceKind.ExternalSideEffectObservation))
        {
            evidence.Add(new VerificationEvidence(
                VerificationEvidenceKind.ExternalSideEffectObservation,
                AgentLoopCode.AllStepsCommitted,
                $"Completed {request.Steps.Count} verified step(s) for goal '{request.Goal}'.",
                _clock.UtcNow));
        }

        return new AgentTaskReport(
            OperationResult.Committed(request.CorrelationId, evidence),
            trace);
    }

    public async Task<AgentTaskReport> ExecutePlannedAsync(
        CorrelationId correlationId,
        string goal,
        IAgentPlanner planner,
        int maxSteps = AgentTaskRequest.MaxAllowedSteps,
        DateTimeOffset? deadlineUtc = null,
        CancellationToken cancellationToken = default)
    {
        ArgumentNullException.ThrowIfNull(correlationId);
        if (string.IsNullOrWhiteSpace(goal))
        {
            throw new ArgumentException("Goal is required.", nameof(goal));
        }

        ArgumentNullException.ThrowIfNull(planner);
        if (maxSteps <= 0 || maxSteps > AgentTaskRequest.MaxAllowedSteps)
        {
            throw new ArgumentOutOfRangeException(
                nameof(maxSteps),
                maxSteps,
                $"MaxSteps must be between 1 and {AgentTaskRequest.MaxAllowedSteps}.");
        }

        string trimmedGoal = goal.Trim();
        List<VerifiedTraceEntry> trace = [];
        List<VerificationEvidence> evidence = [];
        bool anyMutationCommitted = false;
        bool isTainted = false;

        for (int stepIndex = 0; stepIndex <= maxSteps; stepIndex++)
        {
            if (cancellationToken.IsCancellationRequested)
            {
                return BuildInterruptedReport(
                    correlationId,
                    anyMutationCommitted,
                    AgentLoopCode.Cancelled,
                    "The planned agent task was cancelled.",
                    evidence,
                    trace,
                    _clock.UtcNow);
            }

            if (deadlineUtc is DateTimeOffset deadline && _clock.UtcNow >= deadline)
            {
                return BuildInterruptedReport(
                    correlationId,
                    anyMutationCommitted,
                    AgentLoopCode.Cancelled,
                    "The planned agent task deadline expired.",
                    evidence,
                    trace,
                    _clock.UtcNow);
            }

            AgentPlannerDecision decision;
            try
            {
                decision = await planner.NextStepAsync(
                    new AgentPlannerContext(correlationId, trimmedGoal, stepIndex, maxSteps, trace, evidence),
                    cancellationToken).ConfigureAwait(false);
            }
            catch (OperationCanceledException)
            {
                return BuildInterruptedReport(
                    correlationId,
                    anyMutationCommitted,
                    AgentLoopCode.Cancelled,
                    "The agent planner was cancelled.",
                    evidence,
                    trace,
                    _clock.UtcNow);
            }

            if (decision.Kind == AgentPlannerDecisionKind.Complete)
            {
                if (!evidence.Any(static item => item.Kind == VerificationEvidenceKind.ExternalSideEffectObservation))
                {
                    return BuildInterruptedReport(
                        correlationId,
                        anyMutationCommitted,
                        AgentLoopCode.PlannerNoObservation,
                        decision.Summary ?? "Planner completed without any verified external observation.",
                        evidence,
                        trace,
                        _clock.UtcNow);
                }

                return new AgentTaskReport(
                    OperationResult.Committed(correlationId, evidence),
                    trace);
            }

            if (decision.Kind == AgentPlannerDecisionKind.Refuse)
            {
                return BuildInterruptedReport(
                    correlationId,
                    anyMutationCommitted,
                    decision.RefusalCode ?? AgentLoopCode.PlannerRefused,
                    decision.RefusalMessage ?? "Planner refused to continue.",
                    evidence,
                    trace,
                    _clock.UtcNow);
            }

            if (stepIndex >= maxSteps)
            {
                return BuildInterruptedReport(
                    correlationId,
                    anyMutationCommitted,
                    AgentLoopCode.StepBudgetExceeded,
                    $"Planner requested more than MaxSteps ({maxSteps}).",
                    evidence,
                    trace,
                    _clock.UtcNow);
            }

            AgentPlanStep step = decision.Step!;
            AgentTaskReport? halted = await ExecuteStepWithGatesAsync(
                correlationId,
                stepIndex,
                step,
                deadlineUtc,
                evidence,
                trace,
                anyMutationCommitted,
                isTainted,
                cancellationToken).ConfigureAwait(false);

            if (halted is not null)
            {
                return halted;
            }

            if (step.Risk == AgentActionRisk.LocalReadOnly)
            {
                isTainted = true;
            }
            else
            {
                anyMutationCommitted = true;
            }
        }

        return BuildInterruptedReport(
            correlationId,
            anyMutationCommitted,
            AgentLoopCode.StepBudgetExceeded,
            $"Planner did not complete within MaxSteps ({maxSteps}).",
            evidence,
            trace,
            _clock.UtcNow);
    }

    private async Task<AgentTaskReport?> ExecuteStepWithGatesAsync(
        CorrelationId correlationId,
        int index,
        AgentPlanStep step,
        DateTimeOffset? deadlineUtc,
        List<VerificationEvidence> evidence,
        List<VerifiedTraceEntry> trace,
        bool anyMutationCommitted,
        bool isTainted,
        CancellationToken cancellationToken)
    {
        if (cancellationToken.IsCancellationRequested)
        {
            return BuildInterruptedReport(
                correlationId,
                anyMutationCommitted,
                AgentLoopCode.Cancelled,
                "The agent task was cancelled.",
                evidence,
                trace,
                _clock.UtcNow);
        }

        if (deadlineUtc is DateTimeOffset deadline && _clock.UtcNow >= deadline)
        {
            return BuildInterruptedReport(
                correlationId,
                anyMutationCommitted,
                AgentLoopCode.Cancelled,
                "The agent task deadline expired.",
                evidence,
                trace,
                _clock.UtcNow);
        }

        if (_capabilityScope is not null)
        {
            (bool allowed, string? denialReason) = _capabilityScope.Evaluate(step);
            if (!allowed)
            {
                DateTimeOffset deniedAt = _clock.UtcNow;
                trace.Add(new VerifiedTraceEntry(
                    index,
                    step.Summary,
                    step.Risk,
                    OperationOutcome.Refused,
                    AgentLoopCode.CapabilityScopeDenied,
                    denialReason,
                    ConfirmationGranted: false,
                    deniedAt));
                return BuildInterruptedReport(
                    correlationId,
                    anyMutationCommitted,
                    AgentLoopCode.CapabilityScopeDenied,
                    denialReason ?? "Step is outside the task capability scope.",
                    evidence,
                    trace,
                    deniedAt);
            }
        }

        bool confirmationGranted = false;

        if (step.Risk == AgentActionRisk.ExternalEffect)
        {
            bool escalateTaint = isTainted && (_capabilityScope?.EscalateExternalAfterUntrustedRead ?? true);
            string approvalSummary = escalateTaint
                ? $"[TAINTED: untrusted data read] {step.Summary}"
                : step.Summary;

            ExternalActionApprovalDecision decision;
            try
            {
                decision = await _externalActionGate.RequestApprovalAsync(
                    new ExternalActionApprovalRequest(correlationId, index, approvalSummary, step.Risk),
                    cancellationToken).ConfigureAwait(false);
            }
            catch (OperationCanceledException)
            {
                return BuildInterruptedReport(
                    correlationId,
                    anyMutationCommitted,
                    AgentLoopCode.Cancelled,
                    "External-action approval was cancelled.",
                    evidence,
                    trace,
                    _clock.UtcNow);
            }

            if (decision != ExternalActionApprovalDecision.Approved)
            {
                DateTimeOffset deniedAt = _clock.UtcNow;
                trace.Add(new VerifiedTraceEntry(
                    index,
                    step.Summary,
                    step.Risk,
                    OperationOutcome.Refused,
                    AgentLoopCode.ConfirmationDenied,
                    "External action was not approved.",
                    ConfirmationGranted: false,
                    deniedAt));

                if (anyMutationCommitted)
                {
                    evidence.Add(new VerificationEvidence(
                        VerificationEvidenceKind.DiagnosticArtifact,
                        AgentLoopCode.ConfirmationDenied,
                        $"Step {index} ({step.Summary}) was denied after earlier mutations committed.",
                        deniedAt));
                    return new AgentTaskReport(
                        OperationResult.Indeterminate(correlationId, evidence),
                        trace);
                }

                OperationResult denied = OperationResult.Refused(
                    correlationId,
                    new RefusalInfo(
                        AgentLoopCode.ConfirmationDenied,
                        $"Step {index} ({step.Summary}) requires explicit confirmation and was denied."),
                    evidence);
                return new AgentTaskReport(denied, trace);
            }

            confirmationGranted = true;
        }

        OperationResult stepResult = step.UiAction is not null
            ? await ExecuteUiStepAsync(step.UiAction, deadlineUtc, cancellationToken).ConfigureAwait(false)
            : await ExecuteMcpStepAsync(correlationId, step.McpTool!, cancellationToken).ConfigureAwait(false);

        foreach (VerificationEvidence item in stepResult.Evidence)
        {
            evidence.Add(item);
        }

        VerificationEvidence? externalObservation = stepResult.Evidence
            .LastOrDefault(static item => item.Kind == VerificationEvidenceKind.ExternalSideEffectObservation);
        VerificationEvidence? lastEvidence = stepResult.Evidence.Count > 0
            ? stepResult.Evidence[^1]
            : null;

        trace.Add(new VerifiedTraceEntry(
            index,
            step.Summary,
            step.Risk,
            stepResult.Outcome,
            externalObservation?.Code ?? stepResult.Refusal?.Code ?? stepResult.Failure?.Code ?? lastEvidence?.Code,
            externalObservation?.Description ?? stepResult.Refusal?.Message ?? stepResult.Failure?.Message ?? lastEvidence?.Description,
            confirmationGranted,
            _clock.UtcNow));

        if (stepResult.Outcome == OperationOutcome.Committed)
        {
            return null;
        }

        return BuildHaltedReport(
            correlationId,
            index,
            step,
            stepResult,
            anyMutationCommitted,
            evidence,
            trace,
            _clock.UtcNow);
    }

    private async Task<OperationResult> ExecuteUiStepAsync(
        VerifyAfterActionRequest uiAction,
        DateTimeOffset? deadlineUtc,
        CancellationToken cancellationToken)
    {
        DateTimeOffset? effectiveDeadline = uiAction.DeadlineUtc;
        if (deadlineUtc is DateTimeOffset taskDeadline
            && (effectiveDeadline is null || taskDeadline < effectiveDeadline.Value))
        {
            effectiveDeadline = taskDeadline;
        }

        return await _runtime.RunAsync(
            uiAction,
            uiAction.CorrelationId,
            effectiveDeadline,
            cancellationToken);
    }

    private async Task<OperationResult> ExecuteMcpStepAsync(
        CorrelationId correlationId,
        McpToolCall call,
        CancellationToken cancellationToken)
    {
        McpToolExecutionResult mcpResult;
        try
        {
            mcpResult = await _mcpToolClient.CallToolAsync(call, cancellationToken);
        }
        catch (OperationCanceledException)
        {
            return OperationResult.Indeterminate(
                correlationId,
                [new VerificationEvidence(
                    VerificationEvidenceKind.DiagnosticArtifact,
                    AgentLoopCode.Cancelled,
                    $"MCP tool '{call.ServerName}/{call.ToolName}' was cancelled.",
                    _clock.UtcNow)]);
        }

        DateTimeOffset now = _clock.UtcNow;

        if (!mcpResult.Succeeded)
        {
            string code = string.IsNullOrWhiteSpace(mcpResult.ErrorCode)
                ? AgentLoopCode.McpToolFailed
                : mcpResult.ErrorCode;
            string detail = string.IsNullOrWhiteSpace(mcpResult.ErrorDetail)
                ? $"MCP tool '{call.ServerName}/{call.ToolName}' failed."
                : mcpResult.ErrorDetail;

            if (mcpResult.DispatchMayHaveOccurred)
            {
                return OperationResult.Indeterminate(
                    correlationId,
                    [new VerificationEvidence(VerificationEvidenceKind.DiagnosticArtifact, code, detail, now)]);
            }

            if (string.Equals(code, AgentLoopCode.McpToolUnavailable, StringComparison.Ordinal)
                || string.Equals(code, AgentLoopCode.McpInvalidArguments, StringComparison.Ordinal))
            {
                return OperationResult.Refused(correlationId, new RefusalInfo(code, detail));
            }

            return OperationResult.Failed(correlationId, new FailureInfo(code, detail, isTransient: false));
        }

        if (string.IsNullOrWhiteSpace(mcpResult.VerifiedObservationCode))
        {
            return OperationResult.Indeterminate(
                correlationId,
                [
                    new VerificationEvidence(
                        VerificationEvidenceKind.OsApiReturn,
                        call.ToolName,
                        mcpResult.ObservedSummary ?? "MCP tool returned success.",
                        now),
                    new VerificationEvidence(
                        VerificationEvidenceKind.DiagnosticArtifact,
                        AgentLoopCode.McpVerificationMissing,
                        $"MCP tool '{call.ServerName}/{call.ToolName}' returned success without verified observation evidence.",
                        now)
                ]);
        }

        return OperationResult.Committed(
            correlationId,
            [new VerificationEvidence(
                VerificationEvidenceKind.ExternalSideEffectObservation,
                mcpResult.VerifiedObservationCode,
                mcpResult.ObservedSummary ?? $"Verified MCP tool '{call.ServerName}/{call.ToolName}'.",
                now)]);
    }

    private static AgentTaskReport BuildInterruptedReport(
        CorrelationId correlationId,
        bool anyMutationCommitted,
        string code,
        string message,
        List<VerificationEvidence> evidence,
        List<VerifiedTraceEntry> trace,
        DateTimeOffset nowUtc)
    {
        if (anyMutationCommitted)
        {
            evidence.Add(new VerificationEvidence(VerificationEvidenceKind.DiagnosticArtifact, code, message, nowUtc));
            return new AgentTaskReport(
                OperationResult.Indeterminate(correlationId, evidence),
                trace);
        }

        return new AgentTaskReport(
            OperationResult.Refused(correlationId, new RefusalInfo(code, message), evidence),
            trace);
    }

    private static AgentTaskReport BuildHaltedReport(
        CorrelationId correlationId,
        int stepIndex,
        AgentPlanStep step,
        OperationResult stepResult,
        bool anyMutationCommitted,
        List<VerificationEvidence> evidence,
        List<VerifiedTraceEntry> trace,
        DateTimeOffset nowUtc)
    {
        if (anyMutationCommitted || stepResult.Outcome == OperationOutcome.Indeterminate)
        {
            VerificationEvidence? lastEvidence = stepResult.Evidence.Count > 0
                ? stepResult.Evidence[^1]
                : null;
            string code = lastEvidence?.Code
                ?? stepResult.Refusal?.Code
                ?? stepResult.Failure?.Code
                ?? AgentLoopCode.StepIndeterminate;
            string message = $"Halted at step {stepIndex} ({step.Summary}): "
                + (lastEvidence?.Description
                    ?? stepResult.Refusal?.Message
                    ?? stepResult.Failure?.Message
                    ?? "Step outcome was not committed.");

            evidence.Add(new VerificationEvidence(VerificationEvidenceKind.DiagnosticArtifact, code, message, nowUtc));

            return new AgentTaskReport(
                OperationResult.Indeterminate(correlationId, evidence),
                trace);
        }

        if (stepResult.Outcome == OperationOutcome.Refused)
        {
            return new AgentTaskReport(
                OperationResult.Refused(
                    correlationId,
                    new RefusalInfo(
                        stepResult.Refusal?.Code ?? AgentLoopCode.StepRefused,
                        $"Refused at step {stepIndex} ({step.Summary}): {stepResult.Refusal?.Message}"),
                    evidence),
                trace);
        }

        return new AgentTaskReport(
            OperationResult.Failed(
                correlationId,
                new FailureInfo(
                    stepResult.Failure?.Code ?? AgentLoopCode.StepFailed,
                    $"Failed at step {stepIndex} ({step.Summary}): {stepResult.Failure?.Message}",
                    stepResult.Failure?.IsTransient ?? false),
                evidence),
            trace);
    }
}
