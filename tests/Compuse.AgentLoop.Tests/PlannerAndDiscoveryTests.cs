using System.Net;
using System.Text;
using System.Text.Json;
using Compuse.Contracts;

namespace Compuse.AgentLoop.Tests;

[TestClass]
public sealed class PlannerAndDiscoveryTests
{
    [TestMethod]
    public async Task OpenAiCompatiblePlannerParsesExecuteMcpCompleteAndEnforcesServerAllowlist()
    {
        Queue<string> responses = new(
        [
            WrapCompletion("{\"decision\":\"execute_mcp\",\"server\":\"storage\",\"tool\":\"download\",\"arguments\":{\"id\":\"v1\"},\"risk\":\"local_mutating\",\"summary\":\"Download clip\"}"),
            WrapCompletion("{\"decision\":\"execute_mcp\",\"server\":\"forbidden\",\"tool\":\"drop\",\"arguments\":{},\"risk\":\"external_effect\",\"summary\":\"Forbidden server\"}"),
            WrapCompletion("```json\n{\"decision\":\"complete\",\"summary\":\"All done\"}\n```")
        ]);

        using HttpClient httpClient = new(new StubHttpHandler(() => responses.Dequeue()));
        using OpenAiCompatibleAgentPlanner planner = new(
            new OpenAiPlannerOptions(
                new Uri("http://localhost:11434/v1/chat/completions"),
                "local-model",
                allowedMcpServers: ["storage", "chat"]),
            httpClient);

        AgentPlannerContext ctx = new(CorrelationId.New(), "Deliver clip", 0, 5, [], []);

        AgentPlannerDecision d1 = await planner.NextStepAsync(ctx, CancellationToken.None);
        Assert.AreEqual(AgentPlannerDecisionKind.ExecuteStep, d1.Kind);
        Assert.AreEqual("storage", d1.Step!.McpTool!.ServerName);
        Assert.AreEqual(AgentActionRisk.LocalMutating, d1.Step.Risk);

        AgentPlannerDecision d2 = await planner.NextStepAsync(ctx, CancellationToken.None);
        Assert.AreEqual(AgentPlannerDecisionKind.Refuse, d2.Kind);
        Assert.AreEqual(AgentLoopCode.McpToolUnavailable, d2.RefusalCode);

        AgentPlannerDecision d3 = await planner.NextStepAsync(ctx, CancellationToken.None);
        Assert.AreEqual(AgentPlannerDecisionKind.Complete, d3.Kind);
        Assert.AreEqual("All done", d3.Summary);
    }

    [TestMethod]
    public async Task OpenAiCompatiblePlannerFailsClosedOnMalformedJson()
    {
        using HttpClient httpClient = new(new StubHttpHandler(() => WrapCompletion("not json at all")));
        using OpenAiCompatibleAgentPlanner planner = new(
            new OpenAiPlannerOptions(new Uri("http://localhost:11434/v1/chat/completions"), "local-model"),
            httpClient);

        AgentPlannerDecision decision = await planner.NextStepAsync(
            new AgentPlannerContext(CorrelationId.New(), "Goal", 0, 3, [], []),
            CancellationToken.None);

        Assert.AreEqual(AgentPlannerDecisionKind.Refuse, decision.Kind);
        Assert.AreEqual(AgentLoopCode.PlannerRefused, decision.RefusalCode);
    }

    [TestMethod]
    public void RoutineDiscoveryEngineFindsRepeatedCommittedMultiStepSequences()
    {
        DateTimeOffset now = DateTimeOffset.UtcNow;
        TraceDatasetRecord[] records =
        [
            new("run-1", "Edit", 0, "Download clip", AgentActionRisk.LocalMutating, OperationOutcome.Committed, "ok", "ok", false, now),
            new("run-1", "Edit", 1, "Send reply", AgentActionRisk.ExternalEffect, OperationOutcome.Committed, "sent", "sent", true, now),
            new("run-2", "Edit", 0, "Download clip", AgentActionRisk.LocalMutating, OperationOutcome.Committed, "ok", "ok", false, now),
            new("run-2", "Edit", 1, "Send reply", AgentActionRisk.ExternalEffect, OperationOutcome.Committed, "sent", "sent", true, now),
            new("run-3", "Failed", 0, "Download clip", AgentActionRisk.LocalMutating, OperationOutcome.Failed, "err", "err", false, now),
            new("run-3", "Failed", 1, "Send reply", AgentActionRisk.ExternalEffect, OperationOutcome.Refused, "denied", "denied", false, now)
        ];

        IReadOnlyList<RoutineCandidate> candidates = RoutineDiscoveryEngine.Discover(records, minimumOccurrences: 2);

        Assert.AreEqual(1, candidates.Count);
        Assert.AreEqual(2, candidates[0].OccurrenceCount);
        Assert.IsTrue(candidates[0].ContainsExternalEffect);
        Assert.AreEqual(2, candidates[0].StepSummaries.Count);
    }

    private static string WrapCompletion(string content) =>
        JsonSerializer.Serialize(new
        {
            choices = new[]
            {
                new
                {
                    message = new
                    {
                        role = "assistant",
                        content
                    }
                }
            }
        });

    private sealed class StubHttpHandler : HttpMessageHandler
    {
        private readonly Func<string> _nextBody;

        public StubHttpHandler(Func<string> nextBody)
        {
            _nextBody = nextBody;
        }

        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
        {
            HttpResponseMessage message = new(HttpStatusCode.OK)
            {
                Content = new StringContent(_nextBody(), Encoding.UTF8, "application/json")
            };
            return Task.FromResult(message);
        }
    }
}
