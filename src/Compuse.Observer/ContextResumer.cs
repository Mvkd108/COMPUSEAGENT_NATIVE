namespace Compuse.Observer;

public sealed record ContextResumeSnapshot(
    string Query,
    int MatchCount,
    DateTimeOffset? LastActivityUtc,
    string? LastProcessName,
    string? LastWindowTitle,
    SessionAttentionState LastAttentionState,
    string LastAttentionReason,
    IReadOnlyList<string> ActiveProcesses,
    IReadOnlyList<string> RecentWindowTitles,
    IReadOnlyList<TimelineEntry> RecentEntries,
    bool IsUntrustedScreenData = true);

public static class ContextResumer
{
    public static ContextResumeSnapshot BuildResume(
        ITimelineStore store,
        string query,
        DateTimeOffset? sinceUtc = null,
        int maxEntries = 25)
    {
        ArgumentNullException.ThrowIfNull(store);
        if (string.IsNullOrWhiteSpace(query))
        {
            throw new ArgumentException("Query is required for context resume.", nameof(query));
        }

        if (maxEntries <= 0)
        {
            throw new ArgumentOutOfRangeException(nameof(maxEntries), maxEntries, "maxEntries must be positive.");
        }

        string trimmedQuery = query.Trim();
        IReadOnlyList<TimelineEntry> matches = store.Recall(
            query: trimmedQuery,
            processName: null,
            sinceUtc: sinceUtc,
            maxResults: maxEntries);

        if (matches.Count == 0)
        {
            return new ContextResumeSnapshot(
                trimmedQuery,
                MatchCount: 0,
                LastActivityUtc: null,
                LastProcessName: null,
                LastWindowTitle: null,
                LastAttentionState: SessionAttentionState.Idle,
                LastAttentionReason: "No matching timeline entries found.",
                ActiveProcesses: [],
                RecentWindowTitles: [],
                RecentEntries: [],
                IsUntrustedScreenData: true);
        }

        TimelineEntry latest = matches[0];
        (SessionAttentionState state, _, string reason) = SessionStateClassifier.Classify(
            latest.WindowTitle,
            latest.RedactedText);

        string[] processes = matches
            .Select(static entry => entry.ProcessName)
            .Distinct(StringComparer.OrdinalIgnoreCase)
            .ToArray();

        string[] titles = matches
            .Select(static entry => entry.WindowTitle)
            .Where(static title => !string.IsNullOrWhiteSpace(title))
            .Distinct(StringComparer.OrdinalIgnoreCase)
            .Take(10)
            .ToArray();

        return new ContextResumeSnapshot(
            trimmedQuery,
            matches.Count,
            latest.ObservedAtUtc,
            latest.ProcessName,
            latest.WindowTitle,
            state,
            reason,
            processes,
            titles,
            matches,
            IsUntrustedScreenData: true);
    }
}
