using Compuse.Contracts;
using Compuse.VerifyAfterAction;

namespace Compuse.AgentLoop;

public enum AgentActionRisk
{
    LocalReadOnly = 1,
    LocalMutating = 2,
    ExternalEffect = 3
}

public enum ExternalActionApprovalDecision
{
    Denied = 0,
    Approved = 1
}

public sealed record ExternalActionApprovalRequest(
    CorrelationId CorrelationId,
    int StepIndex,
    string ActionSummary,
    AgentActionRisk Risk);

public interface IExternalActionGate
{
    public ValueTask<ExternalActionApprovalDecision> RequestApprovalAsync(
        ExternalActionApprovalRequest request,
        CancellationToken cancellationToken);
}

public sealed class DenyAllExternalActionGate : IExternalActionGate
{
    public static readonly DenyAllExternalActionGate Instance = new();

    public ValueTask<ExternalActionApprovalDecision> RequestApprovalAsync(
        ExternalActionApprovalRequest request,
        CancellationToken cancellationToken)
    {
        ArgumentNullException.ThrowIfNull(request);
        cancellationToken.ThrowIfCancellationRequested();
        return ValueTask.FromResult(ExternalActionApprovalDecision.Denied);
    }
}

public sealed record McpToolCall
{
    public McpToolCall(
        string serverName,
        string toolName,
        string argumentsJson,
        AgentActionRisk risk,
        string summary)
    {
        if (string.IsNullOrWhiteSpace(serverName))
        {
            throw new ArgumentException("Server name is required.", nameof(serverName));
        }

        if (string.IsNullOrWhiteSpace(toolName))
        {
            throw new ArgumentException("Tool name is required.", nameof(toolName));
        }

        if (string.IsNullOrWhiteSpace(argumentsJson))
        {
            throw new ArgumentException("Arguments JSON is required.", nameof(argumentsJson));
        }

        if (!Enum.IsDefined(risk))
        {
            throw new ArgumentOutOfRangeException(nameof(risk), risk, "Action risk must be a defined value.");
        }

        if (string.IsNullOrWhiteSpace(summary))
        {
            throw new ArgumentException("Summary is required.", nameof(summary));
        }

        ServerName = serverName.Trim();
        ToolName = toolName.Trim();
        ArgumentsJson = argumentsJson;
        Risk = risk;
        Summary = summary.Trim();
    }

    public string ServerName { get; }

    public string ToolName { get; }

    public string ArgumentsJson { get; }

    public AgentActionRisk Risk { get; }

    public string Summary { get; }
}

public sealed record McpToolExecutionResult(
    bool Succeeded,
    string? VerifiedObservationCode,
    string? ObservedSummary,
    string? ErrorCode = null,
    string? ErrorDetail = null,
    bool DispatchMayHaveOccurred = false);

public interface IMcpToolClient
{
    public ValueTask<McpToolExecutionResult> CallToolAsync(McpToolCall request, CancellationToken cancellationToken);
}

public sealed class UnavailableMcpToolClient : IMcpToolClient
{
    public static readonly UnavailableMcpToolClient Instance = new();

    public ValueTask<McpToolExecutionResult> CallToolAsync(McpToolCall request, CancellationToken cancellationToken)
    {
        ArgumentNullException.ThrowIfNull(request);
        cancellationToken.ThrowIfCancellationRequested();
        return ValueTask.FromResult(
            new McpToolExecutionResult(
                Succeeded: false,
                VerifiedObservationCode: null,
                ObservedSummary: null,
                ErrorCode: AgentLoopCode.McpToolUnavailable,
                ErrorDetail: $"No MCP client is configured for server '{request.ServerName}'.",
                DispatchMayHaveOccurred: false));
    }
}

public sealed record AgentPlanStep
{
    private AgentPlanStep(
        VerifyAfterActionRequest? uiAction,
        McpToolCall? mcpTool,
        AgentActionRisk risk,
        string summary)
    {
        UiAction = uiAction;
        McpTool = mcpTool;
        Risk = risk;
        Summary = summary;
    }

    public VerifyAfterActionRequest? UiAction { get; }

    public McpToolCall? McpTool { get; }

    public AgentActionRisk Risk { get; }

    public string Summary { get; }

    public static AgentPlanStep FromUiAction(
        VerifyAfterActionRequest request,
        AgentActionRisk risk,
        string summary)
    {
        ArgumentNullException.ThrowIfNull(request);
        if (!Enum.IsDefined(risk))
        {
            throw new ArgumentOutOfRangeException(nameof(risk), risk, "Action risk must be a defined value.");
        }

        if (string.IsNullOrWhiteSpace(summary))
        {
            throw new ArgumentException("Summary is required.", nameof(summary));
        }

        return new AgentPlanStep(request, mcpTool: null, risk, summary.Trim());
    }

    public static AgentPlanStep FromMcpTool(McpToolCall call)
    {
        ArgumentNullException.ThrowIfNull(call);
        return new AgentPlanStep(uiAction: null, call, call.Risk, call.Summary);
    }
}

public sealed record AgentTaskRequest
{
    public const int MaxAllowedSteps = 64;

    public AgentTaskRequest(
        CorrelationId correlationId,
        string goal,
        IReadOnlyList<AgentPlanStep> steps,
        int? maxSteps = null,
        DateTimeOffset? deadlineUtc = null)
    {
        ArgumentNullException.ThrowIfNull(correlationId);

        if (string.IsNullOrWhiteSpace(goal))
        {
            throw new ArgumentException("Goal is required.", nameof(goal));
        }

        ArgumentNullException.ThrowIfNull(steps);
        if (steps.Count == 0)
        {
            throw new ArgumentException("At least one step is required.", nameof(steps));
        }

        int resolvedMax = maxSteps ?? steps.Count;
        if (resolvedMax <= 0 || resolvedMax > MaxAllowedSteps)
        {
            throw new ArgumentOutOfRangeException(nameof(maxSteps), resolvedMax, $"MaxSteps must be between 1 and {MaxAllowedSteps}.");
        }

        CorrelationId = correlationId;
        Goal = goal.Trim();
        Steps = steps.ToArray();
        MaxSteps = resolvedMax;
        DeadlineUtc = deadlineUtc;
    }

    public CorrelationId CorrelationId { get; }

    public string Goal { get; }

    public IReadOnlyList<AgentPlanStep> Steps { get; }

    public int MaxSteps { get; }

    public DateTimeOffset? DeadlineUtc { get; }
}

public sealed record VerifiedTraceEntry(
    int StepIndex,
    string ActionSummary,
    AgentActionRisk Risk,
    OperationOutcome Outcome,
    string? ObservedEffectCode,
    string? ObservedEffectDetail,
    bool ConfirmationGranted,
    DateTimeOffset RecordedAtUtc);

public sealed record AgentTaskReport(
    OperationResult Result,
    IReadOnlyList<VerifiedTraceEntry> Trace);
