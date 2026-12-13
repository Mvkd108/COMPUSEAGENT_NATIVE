using System.Text.Json;
using Compuse.Contracts;
using Compuse.Runtime;

namespace Compuse.AgentLoop.Tests;

[TestClass]
public sealed class RoutineReplayTests
{
    [TestMethod]
    public async Task RecordPersistCompileAndReplayPreservesExternalActionGate()
    {
        string tempDir = Path.Combine(Path.GetTempPath(), $"compuse-routines-{Guid.NewGuid():N}");
        try
        {
            await using OperationRuntime runtime = new(new SystemOperationClock());
            ScriptedMcpClient mcpClient = new((call, _) =>
                new McpToolExecutionResult(Succeeded: true, VerifiedObservationCode: $"ok_{call.ToolName}", ObservedSummary: call.Summary));
            AllowAllGate allowGate = new();
            AgentTaskRunner recordingRunner = new(runtime, externalActionGate: allowGate, mcpToolClient: mcpClient);

            AgentTaskRequest sourceRequest = new(
                CorrelationId.New(),
                "Export and send draft",
                [
                    AgentPlanStep.FromMcpTool(new McpToolCall("storage", "download", "{\"file\":\"{{video}}\"}", AgentActionRisk.LocalMutating, "Download {{video}}")),
                    AgentPlanStep.FromMcpTool(new McpToolCall("chat", "send", "{\"to\":\"{{client}}\"}", AgentActionRisk.ExternalEffect, "Send to {{client}}"))
                ]);

            AgentTaskReport committed = await recordingRunner.ExecuteAsync(sourceRequest, CancellationToken.None);
            Assert.AreEqual(OperationOutcome.Committed, committed.Result.Outcome);

            RoutineDefinition recorded = RoutineRecorder.RecordFromCommittedReport(
                "client-video-delivery",
                "Client Video Delivery",
                sourceRequest,
                committed,
                DateTimeOffset.UtcNow);

            RoutineStore store = new(tempDir);
            store.Save(recorded);

            RoutineDefinition? reloaded = store.Load("client-video-delivery");
            Assert.IsNotNull(reloaded);
            Assert.AreEqual(2, reloaded.Steps.Count);
            Assert.AreEqual(AgentActionRisk.ExternalEffect, reloaded.Steps[1].Risk);
            Assert.AreEqual(1, store.ListAll().Count);

            AgentTaskRequest replayRequest = RoutineCompiler.Compile(
                reloaded,
                CorrelationId.New(),
                new Dictionary<string, string>
                {
                    ["video"] = "clip\"quoted.mp4",
                    ["client"] = "Alex"
                });

            using (JsonDocument argsDoc = JsonDocument.Parse(replayRequest.Steps[0].McpTool!.ArgumentsJson))
            {
                Assert.AreEqual("clip\"quoted.mp4", argsDoc.RootElement.GetProperty("file").GetString());
            }

            AgentTaskRunner replayWithDefaultDenyGate = new(runtime, mcpToolClient: mcpClient);
            AgentTaskReport replayReport = await replayWithDefaultDenyGate.ExecuteAsync(replayRequest, CancellationToken.None);

            Assert.AreEqual(OperationOutcome.Indeterminate, replayReport.Result.Outcome);
            Assert.IsTrue(replayReport.Result.Evidence.Any(static item => item.Code == AgentLoopCode.ConfirmationDenied));
        }
        finally
        {
            if (Directory.Exists(tempDir))
            {
                Directory.Delete(tempDir, recursive: true);
            }
        }
    }

    [TestMethod]
    public void RecordFromCommittedReportRejectsNonCommittedReport()
    {
        AgentTaskRequest request = new(
            CorrelationId.New(),
            "Goal",
            [AgentPlanStep.FromMcpTool(new McpToolCall("files", "read", "{}", AgentActionRisk.LocalReadOnly, "Read"))]);

        AgentTaskReport refusedReport = new(
            OperationResult.Refused(request.CorrelationId, new RefusalInfo("denied", "Denied")),
            []);

        _ = Assert.Throws<InvalidOperationException>(() =>
            RoutineRecorder.RecordFromCommittedReport("bad", "Bad", request, refusedReport, DateTimeOffset.UtcNow));
    }

    [TestMethod]
    public void CompileThrowsWhenRequiredParameterIsMissing()
    {
        RoutineDefinition routine = new(
            "r1",
            "Routine 1",
            "Process {{project}}",
            [
                new RoutineStepTemplate("files", "read", "{\"path\":\"{{file}}\"}", AgentActionRisk.LocalReadOnly, "Read {{file}}")
            ],
            DateTimeOffset.UtcNow);

        _ = Assert.Throws<KeyNotFoundException>(() =>
            RoutineCompiler.Compile(
                routine,
                CorrelationId.New(),
                new Dictionary<string, string> { ["project"] = "alpha" }));
    }

    private sealed class AllowAllGate : IExternalActionGate
    {
        public ValueTask<ExternalActionApprovalDecision> RequestApprovalAsync(
            ExternalActionApprovalRequest request,
            CancellationToken cancellationToken) => ValueTask.FromResult(ExternalActionApprovalDecision.Approved);
    }

    private sealed class ScriptedMcpClient : IMcpToolClient
    {
        private readonly Func<McpToolCall, CancellationToken, McpToolExecutionResult> _handler;

        public ScriptedMcpClient(Func<McpToolCall, CancellationToken, McpToolExecutionResult> handler)
        {
            _handler = handler;
        }

        public ValueTask<McpToolExecutionResult> CallToolAsync(McpToolCall call, CancellationToken cancellationToken) =>
            ValueTask.FromResult(_handler(call, cancellationToken));
    }
}
