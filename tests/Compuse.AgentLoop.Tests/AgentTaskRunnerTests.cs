using Compuse.Contracts;
using Compuse.Runtime;
using Compuse.VerifyAfterAction;

namespace Compuse.AgentLoop.Tests;

[TestClass]
public sealed class AgentTaskRunnerTests
{
    [TestMethod]
    public async Task ExecuteAsyncCommitsMultiStepUiAndMcpWorkflowAndRecordsTrace()
    {
        await using OperationRuntime runtime = new(new SystemOperationClock());
        ScriptedVerifyHandler uiHandler = new((request, _) =>
            OperationResult.Committed(
                request.CorrelationId,
                [new VerificationEvidence(VerificationEvidenceKind.ExternalSideEffectObservation, "element_label_observed", "Export completed", DateTimeOffset.UtcNow)]));
        runtime.Register(uiHandler);

        ScriptedMcpClient mcpClient = new((call, _) =>
            new McpToolExecutionResult(
                Succeeded: true,
                VerifiedObservationCode: "file_downloaded",
                ObservedSummary: $"Downloaded via {call.ServerName}/{call.ToolName}"));

        AllowAllGate gate = new();
        AgentTaskRunner runner = new(runtime, externalActionGate: gate, mcpToolClient: mcpClient);

        AgentTaskRequest request = new(
            CorrelationId.New(),
            "Download video, export draft, and send reply",
            [
                AgentPlanStep.FromMcpTool(new McpToolCall("storage", "download_file", "{\"id\":\"v1\"}", AgentActionRisk.LocalMutating, "Download client video")),
                AgentPlanStep.FromUiAction(CreateUiRequest(), AgentActionRisk.LocalMutating, "Export edited draft"),
                AgentPlanStep.FromMcpTool(new McpToolCall("chat", "send_message", "{\"to\":\"alex\"}", AgentActionRisk.ExternalEffect, "Send finished video to Alex"))
            ]);

        AgentTaskReport report = await runner.ExecuteAsync(request, CancellationToken.None);

        Assert.AreEqual(OperationOutcome.Committed, report.Result.Outcome);
        Assert.AreEqual(3, report.Trace.Count);
        Assert.IsFalse(report.Trace[0].ConfirmationGranted);
        Assert.IsFalse(report.Trace[1].ConfirmationGranted);
        Assert.IsTrue(report.Trace[2].ConfirmationGranted);
        Assert.AreEqual(1, gate.Requests.Count);
        Assert.AreEqual(2, mcpClient.Calls.Count);
        Assert.AreEqual(1, uiHandler.CallCount);
    }

    [TestMethod]
    public async Task ExecuteAsyncRefusesExternalActionWhenDefaultGateDeniesWithoutDispatch()
    {
        await using OperationRuntime runtime = new(new SystemOperationClock());
        ScriptedMcpClient mcpClient = new((_, _) =>
            new McpToolExecutionResult(Succeeded: true, VerifiedObservationCode: "sent", ObservedSummary: "Sent"));

        AgentTaskRunner runner = new(runtime, mcpToolClient: mcpClient);

        AgentTaskRequest request = new(
            CorrelationId.New(),
            "Send external reply",
            [
                AgentPlanStep.FromMcpTool(new McpToolCall("chat", "send_message", "{\"to\":\"alex\"}", AgentActionRisk.ExternalEffect, "Send reply"))
            ]);

        AgentTaskReport report = await runner.ExecuteAsync(request, CancellationToken.None);

        Assert.AreEqual(OperationOutcome.Refused, report.Result.Outcome);
        Assert.AreEqual(AgentLoopCode.ConfirmationDenied, report.Result.Refusal?.Code);
        Assert.AreEqual(0, mcpClient.Calls.Count);
        Assert.AreEqual(1, report.Trace.Count);
        Assert.IsFalse(report.Trace[0].ConfirmationGranted);
    }

    [TestMethod]
    public async Task ExecuteAsyncReturnsIndeterminateWhenExternalStepDeniedAfterEarlierMutation()
    {
        await using OperationRuntime runtime = new(new SystemOperationClock());
        ScriptedMcpClient mcpClient = new((_, _) =>
            new McpToolExecutionResult(Succeeded: true, VerifiedObservationCode: "downloaded", ObservedSummary: "Downloaded"));

        AgentTaskRunner runner = new(runtime, mcpToolClient: mcpClient);

        AgentTaskRequest request = new(
            CorrelationId.New(),
            "Download then send",
            [
                AgentPlanStep.FromMcpTool(new McpToolCall("storage", "download", "{}", AgentActionRisk.LocalMutating, "Download file")),
                AgentPlanStep.FromMcpTool(new McpToolCall("chat", "send", "{}", AgentActionRisk.ExternalEffect, "Send reply"))
            ]);

        AgentTaskReport report = await runner.ExecuteAsync(request, CancellationToken.None);

        Assert.AreEqual(OperationOutcome.Indeterminate, report.Result.Outcome);
        Assert.IsTrue(report.Result.Evidence.Any(static item => item.Code == AgentLoopCode.ConfirmationDenied));
        Assert.AreEqual(1, mcpClient.Calls.Count);
        Assert.AreEqual(2, report.Trace.Count);
    }

    [TestMethod]
    public async Task ExecuteAsyncTreatsUnverifiedMcpSuccessAsIndeterminateAndHalts()
    {
        await using OperationRuntime runtime = new(new SystemOperationClock());
        ScriptedMcpClient mcpClient = new((_, _) =>
            new McpToolExecutionResult(Succeeded: true, VerifiedObservationCode: null, ObservedSummary: "API returned 200"));

        AgentTaskRunner runner = new(runtime, mcpToolClient: mcpClient);

        AgentTaskRequest request = new(
            CorrelationId.New(),
            "Two-step MCP workflow",
            [
                AgentPlanStep.FromMcpTool(new McpToolCall("files", "write", "{}", AgentActionRisk.LocalMutating, "Write file")),
                AgentPlanStep.FromMcpTool(new McpToolCall("files", "rename", "{}", AgentActionRisk.LocalMutating, "Rename file"))
            ]);

        AgentTaskReport report = await runner.ExecuteAsync(request, CancellationToken.None);

        Assert.AreEqual(OperationOutcome.Indeterminate, report.Result.Outcome);
        Assert.IsTrue(report.Result.Evidence.Any(static item => item.Code == AgentLoopCode.McpVerificationMissing));
        Assert.AreEqual(1, mcpClient.Calls.Count);
    }

    [TestMethod]
    public async Task ExecuteAsyncRefusesWhenPlanExceedsStepBudget()
    {
        await using OperationRuntime runtime = new(new SystemOperationClock());
        ScriptedMcpClient mcpClient = new((_, _) =>
            new McpToolExecutionResult(Succeeded: true, VerifiedObservationCode: "ok", ObservedSummary: "ok"));

        AgentTaskRunner runner = new(runtime, mcpToolClient: mcpClient);

        AgentTaskRequest request = new(
            CorrelationId.New(),
            "Over-budget plan",
            [
                AgentPlanStep.FromMcpTool(new McpToolCall("files", "a", "{}", AgentActionRisk.LocalReadOnly, "Step A")),
                AgentPlanStep.FromMcpTool(new McpToolCall("files", "b", "{}", AgentActionRisk.LocalReadOnly, "Step B"))
            ],
            maxSteps: 1);

        AgentTaskReport report = await runner.ExecuteAsync(request, CancellationToken.None);

        Assert.AreEqual(OperationOutcome.Refused, report.Result.Outcome);
        Assert.AreEqual(AgentLoopCode.StepBudgetExceeded, report.Result.Refusal?.Code);
        Assert.AreEqual(0, mcpClient.Calls.Count);
        Assert.AreEqual(0, report.Trace.Count);
    }

    private static VerifyAfterActionRequest CreateUiRequest()
    {
        return new VerifyAfterActionRequest(
            CorrelationId.New(),
            pid: 42,
            windowId: 100,
            VerifyAfterActionSpec.ElementClick(new ElementReference(role: "Button", labelEquals: "Export")),
            VerifyAfterPostcondition.LabelContains("Exported", new ElementReference(role: "Text", nameContains: "Status")));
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

        public List<McpToolCall> Calls { get; } = [];

        public ValueTask<McpToolExecutionResult> CallToolAsync(McpToolCall call, CancellationToken cancellationToken)
        {
            Calls.Add(call);
            return ValueTask.FromResult(_handler(call, cancellationToken));
        }
    }

    private sealed class ScriptedVerifyHandler : IOperationHandler<VerifyAfterActionRequest>
    {
        private readonly Func<VerifyAfterActionRequest, OperationExecutionContext, OperationResult> _handler;

        public ScriptedVerifyHandler(Func<VerifyAfterActionRequest, OperationExecutionContext, OperationResult> handler)
        {
            _handler = handler;
        }

        public int CallCount { get; private set; }

        public ValueTask<OperationResult> ExecuteAsync(
            VerifyAfterActionRequest request,
            OperationExecutionContext context,
            CancellationToken cancellationToken)
        {
            CallCount++;
            return ValueTask.FromResult(_handler(request, context));
        }
    }
}
