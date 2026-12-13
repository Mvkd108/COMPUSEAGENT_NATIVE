using Compuse.Contracts;
using Compuse.Runtime;

namespace Compuse.AgentLoop.Tests;

[TestClass]
public sealed class CapabilityGuardTests
{
    [TestMethod]
    public async Task CapabilityScopeBlocksPathTraversalAndDisallowedServersBeforeDispatch()
    {
        string allowedRoot = Path.Combine(Path.GetTempPath(), $"compuse-scope-{Guid.NewGuid():N}");
        TaskCapabilityScope scope = new(
            allowedMcpServers: ["files"],
            allowedMcpTools: ["files/write"],
            allowedPathPrefixes: [allowedRoot]);

        await using OperationRuntime runtime = new(new SystemOperationClock());
        CountingMcpClient mcpClient = new();
        AgentTaskRunner runner = new(runtime, mcpToolClient: mcpClient, capabilityScope: scope);

        string escapedPath = Path.GetFullPath(Path.Combine(allowedRoot, "..", "secret.txt")).Replace("\\", "\\\\", StringComparison.Ordinal);
        AgentTaskRequest escapedRequest = new(
            CorrelationId.New(),
            "Attempt path traversal",
            [
                AgentPlanStep.FromMcpTool(new McpToolCall(
                    "files",
                    "write",
                    $"{{\"path\":\"{escapedPath}\"}}",
                    AgentActionRisk.LocalMutating,
                    "Write outside scope"))
            ]);

        AgentTaskReport report = await runner.ExecuteAsync(escapedRequest, CancellationToken.None);

        Assert.AreEqual(OperationOutcome.Refused, report.Result.Outcome);
        Assert.AreEqual(AgentLoopCode.CapabilityScopeDenied, report.Result.Refusal?.Code);
        Assert.AreEqual(0, mcpClient.CallCount);
    }

    [TestMethod]
    public async Task TaintTrackingMarksExternalActionApprovalAfterUntrustedRead()
    {
        await using OperationRuntime runtime = new(new SystemOperationClock());
        CountingMcpClient mcpClient = new();
        RecordingAllowGate gate = new();
        AgentTaskRunner runner = new(runtime, externalActionGate: gate, mcpToolClient: mcpClient);

        AgentTaskRequest request = new(
            CorrelationId.New(),
            "Read chat then reply",
            [
                AgentPlanStep.FromMcpTool(new McpToolCall("chat", "read_thread", "{}", AgentActionRisk.LocalReadOnly, "Read client thread")),
                AgentPlanStep.FromMcpTool(new McpToolCall("chat", "send_message", "{}", AgentActionRisk.ExternalEffect, "Reply to client"))
            ]);

        AgentTaskReport report = await runner.ExecuteAsync(request, CancellationToken.None);

        Assert.AreEqual(OperationOutcome.Committed, report.Result.Outcome);
        Assert.AreEqual(1, gate.Requests.Count);
        Assert.IsTrue(gate.Requests[0].ActionSummary.StartsWith("[TAINTED: untrusted data read]", StringComparison.Ordinal));
    }

    private sealed class CountingMcpClient : IMcpToolClient
    {
        public int CallCount { get; private set; }

        public ValueTask<McpToolExecutionResult> CallToolAsync(McpToolCall request, CancellationToken cancellationToken)
        {
            CallCount++;
            return ValueTask.FromResult(new McpToolExecutionResult(
                Succeeded: true,
                VerifiedObservationCode: "observed_ok",
                ObservedSummary: request.Summary));
        }
    }

    private sealed class RecordingAllowGate : IExternalActionGate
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
}
