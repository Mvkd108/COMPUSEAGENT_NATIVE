using Compuse.Contracts;
using Compuse.Runtime;

namespace Compuse.AgentLoop.Tests;

[TestClass]
public sealed class AgentPlannerTests
{
    [TestMethod]
    public async Task ExecutePlannedAsyncCommitsWhenPlannerCompletesAfterVerifiedSteps()
    {
        await using OperationRuntime runtime = new(new SystemOperationClock());
        ScriptedMcpClient mcpClient = new((call, _) =>
            new McpToolExecutionResult(
                Succeeded: true,
                VerifiedObservationCode: $"verified_{call.ToolName}",
                ObservedSummary: $"Completed {call.ToolName}"));
        AllowAllGate gate = new();
        AgentTaskRunner runner = new(runtime, externalActionGate: gate, mcpToolClient: mcpClient);

        ScriptedPlanner planner = new(context => context.StepIndex switch
        {
            0 => AgentPlannerDecision.Execute(AgentPlanStep.FromMcpTool(
                new McpToolCall("storage", "download", "{}", AgentActionRisk.LocalMutating, "Download source"))),
            1 => AgentPlannerDecision.Execute(AgentPlanStep.FromMcpTool(
                new McpToolCall("chat", "reply", "{}", AgentActionRisk.ExternalEffect, "Send finished draft"))),
            _ => AgentPlannerDecision.Complete("All steps verified.")
        });

        AgentTaskReport report = await runner.ExecutePlannedAsync(
            CorrelationId.New(),
            "Deliver edited draft",
            planner,
            maxSteps: 4,
            cancellationToken: CancellationToken.None);

        Assert.AreEqual(OperationOutcome.Committed, report.Result.Outcome);
        Assert.AreEqual(2, report.Trace.Count);
        Assert.IsTrue(report.Trace[1].ConfirmationGranted);
        Assert.AreEqual(1, gate.Requests.Count);
    }

    [TestMethod]
    public async Task ExecutePlannedAsyncRefusesWhenPlannerCompletesWithNoVerifiedObservation()
    {
        await using OperationRuntime runtime = new(new SystemOperationClock());
        AgentTaskRunner runner = new(runtime);
        ScriptedPlanner planner = new(_ => AgentPlannerDecision.Complete("Nothing to do."));

        AgentTaskReport report = await runner.ExecutePlannedAsync(
            CorrelationId.New(),
            "No-op goal",
            planner,
            maxSteps: 3,
            cancellationToken: CancellationToken.None);

        Assert.AreEqual(OperationOutcome.Refused, report.Result.Outcome);
        Assert.AreEqual(AgentLoopCode.PlannerNoObservation, report.Result.Refusal?.Code);
        Assert.AreEqual(0, report.Trace.Count);
    }

    [TestMethod]
    public async Task ExecutePlannedAsyncReturnsIndeterminateWhenPlannerRefusesAfterMutation()
    {
        await using OperationRuntime runtime = new(new SystemOperationClock());
        ScriptedMcpClient mcpClient = new((_, _) =>
            new McpToolExecutionResult(Succeeded: true, VerifiedObservationCode: "step_done", ObservedSummary: "Done"));
        AgentTaskRunner runner = new(runtime, mcpToolClient: mcpClient);

        ScriptedPlanner planner = new(context => context.StepIndex == 0
            ? AgentPlannerDecision.Execute(AgentPlanStep.FromMcpTool(
                new McpToolCall("files", "write", "{}", AgentActionRisk.LocalMutating, "Write temp")))
            : AgentPlannerDecision.Refuse("missing_target", "Could not find next target."));

        AgentTaskReport report = await runner.ExecutePlannedAsync(
            CorrelationId.New(),
            "Multi-step goal",
            planner,
            maxSteps: 5,
            cancellationToken: CancellationToken.None);

        Assert.AreEqual(OperationOutcome.Indeterminate, report.Result.Outcome);
        Assert.IsTrue(report.Result.Evidence.Any(static item => item.Code == "missing_target"));
        Assert.AreEqual(1, report.Trace.Count);
    }

    [TestMethod]
    public async Task ExecutePlannedAsyncEnforcesStepBudget()
    {
        await using OperationRuntime runtime = new(new SystemOperationClock());
        ScriptedMcpClient mcpClient = new((_, _) =>
            new McpToolExecutionResult(Succeeded: true, VerifiedObservationCode: "ok", ObservedSummary: "OK"));
        AgentTaskRunner runner = new(runtime, mcpToolClient: mcpClient);

        ScriptedPlanner infinitePlanner = new(context =>
            AgentPlannerDecision.Execute(AgentPlanStep.FromMcpTool(
                new McpToolCall("files", "read", "{}", AgentActionRisk.LocalReadOnly, $"Read {context.StepIndex}"))));

        AgentTaskReport report = await runner.ExecutePlannedAsync(
            CorrelationId.New(),
            "Bounded read loop",
            infinitePlanner,
            maxSteps: 2,
            cancellationToken: CancellationToken.None);

        Assert.AreEqual(OperationOutcome.Refused, report.Result.Outcome);
        Assert.AreEqual(AgentLoopCode.StepBudgetExceeded, report.Result.Refusal?.Code);
        Assert.AreEqual(2, report.Trace.Count);
    }

    [TestMethod]
    public async Task ExecutePlannedAsyncStillDeniesExternalEffectUnderDefaultGate()
    {
        await using OperationRuntime runtime = new(new SystemOperationClock());
        ScriptedMcpClient mcpClient = new((_, _) =>
            new McpToolExecutionResult(Succeeded: true, VerifiedObservationCode: "sent", ObservedSummary: "Sent"));
        AgentTaskRunner runner = new(runtime, mcpToolClient: mcpClient);

        ScriptedPlanner planner = new(_ =>
            AgentPlannerDecision.Execute(AgentPlanStep.FromMcpTool(
                new McpToolCall("chat", "send", "{}", AgentActionRisk.ExternalEffect, "Send message"))));

        AgentTaskReport report = await runner.ExecutePlannedAsync(
            CorrelationId.New(),
            "Send without approval",
            planner,
            maxSteps: 2,
            cancellationToken: CancellationToken.None);

        Assert.AreEqual(OperationOutcome.Refused, report.Result.Outcome);
        Assert.AreEqual(AgentLoopCode.ConfirmationDenied, report.Result.Refusal?.Code);
        Assert.AreEqual(0, mcpClient.CallCount);
    }

    private sealed class ScriptedPlanner : IAgentPlanner
    {
        private readonly Func<AgentPlannerContext, AgentPlannerDecision> _decide;

        public ScriptedPlanner(Func<AgentPlannerContext, AgentPlannerDecision> decide)
        {
            _decide = decide;
        }

        public ValueTask<AgentPlannerDecision> NextStepAsync(
            AgentPlannerContext context,
            CancellationToken cancellationToken) => ValueTask.FromResult(_decide(context));
    }

    private sealed class AllowAllGate : IExternalActionGate
    {
        public List<ExternalActionApprovalRequest> Requests { get; } = [];

        public ValueTask<ExternalActionApprovalDecision> RequestApprovalAsync(
            ExternalActionApprovalRequest request,
            CancellationToken cancellationToken)
        {
            Requests.Add(request);
            return ValueTask.FromResult(ExternalActionApprovalDecision.Approved);
        }
    }

    private sealed class ScriptedMcpClient : IMcpToolClient
    {
        private readonly Func<McpToolCall, CancellationToken, McpToolExecutionResult> _handler;

        public ScriptedMcpClient(Func<McpToolCall, CancellationToken, McpToolExecutionResult> handler)
        {
            _handler = handler;
        }

        public int CallCount { get; private set; }

        public ValueTask<McpToolExecutionResult> CallToolAsync(McpToolCall call, CancellationToken cancellationToken)
        {
            CallCount++;
            return ValueTask.FromResult(_handler(call, cancellationToken));
        }
    }
}
