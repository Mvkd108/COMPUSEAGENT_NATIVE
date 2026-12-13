using Compuse.Contracts;

namespace Compuse.AgentLoop;

public enum AgentPlannerDecisionKind
{
    ExecuteStep = 1,
    Complete = 2,
    Refuse = 3
}

public sealed record AgentPlannerContext(
    CorrelationId CorrelationId,
    string Goal,
    int StepIndex,
    int MaxSteps,
    IReadOnlyList<VerifiedTraceEntry> Trace,
    IReadOnlyList<VerificationEvidence> Evidence);

public sealed record AgentPlannerDecision
{
    private AgentPlannerDecision(
        AgentPlannerDecisionKind kind,
        AgentPlanStep? step,
        string? summary,
        string? refusalCode,
        string? refusalMessage)
    {
        Kind = kind;
        Step = step;
        Summary = summary;
        RefusalCode = refusalCode;
        RefusalMessage = refusalMessage;
    }

    public AgentPlannerDecisionKind Kind { get; }

    public AgentPlanStep? Step { get; }

    public string? Summary { get; }

    public string? RefusalCode { get; }

    public string? RefusalMessage { get; }

    public static AgentPlannerDecision Execute(AgentPlanStep step)
    {
        ArgumentNullException.ThrowIfNull(step);
        return new AgentPlannerDecision(AgentPlannerDecisionKind.ExecuteStep, step, summary: null, refusalCode: null, refusalMessage: null);
    }

    public static AgentPlannerDecision Complete(string? summary = null)
    {
        return new AgentPlannerDecision(
            AgentPlannerDecisionKind.Complete,
            step: null,
            summary: string.IsNullOrWhiteSpace(summary) ? null : summary.Trim(),
            refusalCode: null,
            refusalMessage: null);
    }

    public static AgentPlannerDecision Refuse(string code, string message)
    {
        if (string.IsNullOrWhiteSpace(code))
        {
            throw new ArgumentException("Refusal code is required.", nameof(code));
        }

        if (string.IsNullOrWhiteSpace(message))
        {
            throw new ArgumentException("Refusal message is required.", nameof(message));
        }

        return new AgentPlannerDecision(
            AgentPlannerDecisionKind.Refuse,
            step: null,
            summary: null,
            refusalCode: code.Trim(),
            refusalMessage: message.Trim());
    }
}

public interface IAgentPlanner
{
    public ValueTask<AgentPlannerDecision> NextStepAsync(
        AgentPlannerContext context,
        CancellationToken cancellationToken);
}
