namespace Compuse.AgentLoop;

public enum ExecutionTier
{
    DocumentedApi = 1,
    SemanticBackend = 2,
    UiAutomation = 3,
    CuaDriverBackground = 4,
    Visual = 5,
    AuthorizedForeground = 6
}

public sealed record RouteCandidate
{
    public RouteCandidate(
        ExecutionTier tier,
        string backendId,
        bool isAvailable,
        string? unavailableReason = null)
    {
        if (!Enum.IsDefined(tier))
        {
            throw new ArgumentOutOfRangeException(nameof(tier), tier, "Execution tier must be a defined value.");
        }

        if (string.IsNullOrWhiteSpace(backendId))
        {
            throw new ArgumentException("Backend id is required.", nameof(backendId));
        }

        Tier = tier;
        BackendId = backendId.Trim();
        IsAvailable = isAvailable;
        UnavailableReason = string.IsNullOrWhiteSpace(unavailableReason) ? null : unavailableReason.Trim();
    }

    public ExecutionTier Tier { get; }

    public string BackendId { get; }

    public bool IsAvailable { get; }

    public string? UnavailableReason { get; }
}

public sealed record ActionRouteRequest
{
    public ActionRouteRequest(
        string actionName,
        IReadOnlyList<RouteCandidate> candidates,
        bool foregroundAuthorized = false)
    {
        if (string.IsNullOrWhiteSpace(actionName))
        {
            throw new ArgumentException("Action name is required.", nameof(actionName));
        }

        ArgumentNullException.ThrowIfNull(candidates);

        ActionName = actionName.Trim();
        Candidates = candidates.ToArray();
        ForegroundAuthorized = foregroundAuthorized;
    }

    public string ActionName { get; }

    public IReadOnlyList<RouteCandidate> Candidates { get; }

    public bool ForegroundAuthorized { get; }
}

public sealed record ActionRouteDecision(
    RouteCandidate? SelectedCandidate,
    string? RefusalCode,
    string? RefusalMessage,
    IReadOnlyList<RouteCandidate> EvaluatedTiers)
{
    public bool IsSelected => SelectedCandidate is not null;
}

public static class ActionRoutePolicy
{
    public static ActionRouteDecision Select(ActionRouteRequest request)
    {
        ArgumentNullException.ThrowIfNull(request);

        RouteCandidate[] ordered = request.Candidates
            .OrderBy(static candidate => (int)candidate.Tier)
            .ToArray();

        bool sawAvailableForeground = false;

        foreach (RouteCandidate candidate in ordered)
        {
            if (!candidate.IsAvailable)
            {
                continue;
            }

            if (candidate.Tier == ExecutionTier.AuthorizedForeground && !request.ForegroundAuthorized)
            {
                sawAvailableForeground = true;
                continue;
            }

            return new ActionRouteDecision(
                SelectedCandidate: candidate,
                RefusalCode: null,
                RefusalMessage: null,
                EvaluatedTiers: ordered);
        }

        if (sawAvailableForeground)
        {
            return new ActionRouteDecision(
                SelectedCandidate: null,
                RefusalCode: AgentLoopCode.ForegroundAuthorizationRequired,
                RefusalMessage: $"Action '{request.ActionName}' only has a foreground route available and foreground authorization was not granted.",
                EvaluatedTiers: ordered);
        }

        return new ActionRouteDecision(
            SelectedCandidate: null,
            RefusalCode: AgentLoopCode.NoAvailableRoute,
            RefusalMessage: $"No available execution route exists for action '{request.ActionName}'.",
            EvaluatedTiers: ordered);
    }
}
