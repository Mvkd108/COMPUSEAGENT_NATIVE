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

    public AgentTaskRunner(
        OperationRuntime runtime,
        IOperationClock? clock = null,
        IExternalActionGate? externalActionGate = null,
        IMcpToolClient? mcpToolClient = null)
    {
        ArgumentNullException.ThrowIfNull(runtime);
        _runtime = runtime;
        _clock = clock ?? new SystemOperationClock();
        _externalActionGate = externalActionGate ?? DenyAllExternalActionGate.Instance;
        _mcpToolClient = mcpToolClient ?? UnavailableMcpToolClient.Instance;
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

        for (int index = 0; index < request.Steps.Count; index++)
        {
            if (cancellationToken.IsCancellationRequested)
            {
                return BuildInterruptedReport(
                    request.CorrelationId,
                    anyMutationCommitted,
                    AgentLoopCode.Cancelled,
                    "The agent task was cancelled.",
                    evidence,
                    trace,
                    _clock.UtcNow);
            }

            if (request.DeadlineUtc is DateTimeOffset deadline && _clock.UtcNow >= deadline)
            {
                return BuildInterruptedReport(
                    request.CorrelationId,
                    anyMutationCommitted,
                    AgentLoopCode.Cancelled,
                    "The agent task deadline expired.",
                    evidence,
                    trace,
                    _clock.UtcNow);
            }

            AgentPlanStep step = request.Steps[index];
            bool confirmationGranted = false;

            if (step.Risk == AgentActionRisk.ExternalEffect)
            {
                ExternalActionApprovalDecision decision;
                try
                {
                    decision = await _externalActionGate.RequestApprovalAsync(
                        new ExternalActionApprovalRequest(request.CorrelationId, index, step.Summary, step.Risk),
                        cancellationToken);
                }
                catch (OperationCanceledException)
                {
                    return BuildInterruptedReport(
                        request.CorrelationId,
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
                            OperationResult.Indeterminate(request.CorrelationId, evidence),
                            trace);
                    }

                    OperationResult denied = OperationResult.Refused(
                        request.CorrelationId,
                        new RefusalInfo(
                            AgentLoopCode.ConfirmationDenied,
                            $"Step {index} ({step.Summary}) requires explicit confirmation and was denied."),
                        evidence);
                    return new AgentTaskReport(denied, trace);
                }

                confirmationGranted = true;
            }

            OperationResult stepResult = step.UiAction is not null
                ? await ExecuteUiStepAsync(step.UiAction, request.DeadlineUtc, cancellationToken)
                : await ExecuteMcpStepAsync(request.CorrelationId, step.McpTool!, cancellationToken);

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
                if (step.Risk != AgentActionRisk.LocalReadOnly)
                {
                    anyMutationCommitted = true;
                }

                continue;
            }

            return BuildHaltedReport(
                request.CorrelationId,
                index,
                step,
                stepResult,
                anyMutationCommitted,
                evidence,
                trace,
                _clock.UtcNow);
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

            if (string.Equals(code, AgentLoopCode.McpToolUnavailable, StringComparison.Ordinal))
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
