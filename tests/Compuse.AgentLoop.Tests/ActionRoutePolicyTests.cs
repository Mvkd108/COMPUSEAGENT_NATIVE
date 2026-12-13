namespace Compuse.AgentLoop.Tests;

[TestClass]
public sealed class ActionRoutePolicyTests
{
    [TestMethod]
    public void SelectPrefersLowestAvailableTierRegardlessOfInputOrder()
    {
        ActionRouteRequest request = new(
            "upload_file",
            [
                new RouteCandidate(ExecutionTier.AuthorizedForeground, "foreground-click", isAvailable: true),
                new RouteCandidate(ExecutionTier.CuaDriverBackground, "cua-bg", isAvailable: true),
                new RouteCandidate(ExecutionTier.DocumentedApi, "mcp-storage", isAvailable: false, unavailableReason: "not configured"),
                new RouteCandidate(ExecutionTier.SemanticBackend, "shell-file-op", isAvailable: true),
                new RouteCandidate(ExecutionTier.UiAutomation, "flaui", isAvailable: true)
            ]);

        ActionRouteDecision decision = ActionRoutePolicy.Select(request);

        Assert.IsTrue(decision.IsSelected);
        Assert.AreEqual(ExecutionTier.SemanticBackend, decision.SelectedCandidate!.Tier);
        Assert.AreEqual("shell-file-op", decision.SelectedCandidate.BackendId);
        Assert.AreEqual(ExecutionTier.DocumentedApi, decision.EvaluatedTiers[0].Tier);
    }

    [TestMethod]
    public void SelectRefusesForegroundWhenNotExplicitlyAuthorized()
    {
        ActionRouteRequest request = new(
            "drag_canvas",
            [
                new RouteCandidate(ExecutionTier.DocumentedApi, "mcp", isAvailable: false),
                new RouteCandidate(ExecutionTier.CuaDriverBackground, "cua-bg", isAvailable: false, unavailableReason: "background_unavailable"),
                new RouteCandidate(ExecutionTier.AuthorizedForeground, "cua-fg", isAvailable: true)
            ],
            foregroundAuthorized: false);

        ActionRouteDecision decision = ActionRoutePolicy.Select(request);

        Assert.IsFalse(decision.IsSelected);
        Assert.AreEqual(AgentLoopCode.ForegroundAuthorizationRequired, decision.RefusalCode);
    }

    [TestMethod]
    public void SelectAllowsForegroundWhenExplicitlyAuthorized()
    {
        ActionRouteRequest request = new(
            "drag_canvas",
            [
                new RouteCandidate(ExecutionTier.CuaDriverBackground, "cua-bg", isAvailable: false),
                new RouteCandidate(ExecutionTier.AuthorizedForeground, "cua-fg", isAvailable: true)
            ],
            foregroundAuthorized: true);

        ActionRouteDecision decision = ActionRoutePolicy.Select(request);

        Assert.IsTrue(decision.IsSelected);
        Assert.AreEqual(ExecutionTier.AuthorizedForeground, decision.SelectedCandidate!.Tier);
    }

    [TestMethod]
    public void SelectRefusesWhenNoRouteIsAvailable()
    {
        ActionRouteRequest request = new(
            "unknown_action",
            [
                new RouteCandidate(ExecutionTier.DocumentedApi, "mcp", isAvailable: false),
                new RouteCandidate(ExecutionTier.UiAutomation, "uia", isAvailable: false)
            ]);

        ActionRouteDecision decision = ActionRoutePolicy.Select(request);

        Assert.IsFalse(decision.IsSelected);
        Assert.AreEqual(AgentLoopCode.NoAvailableRoute, decision.RefusalCode);
    }
}
