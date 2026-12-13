using System.Globalization;
using System.Text;

namespace Compuse.Observer;

public enum CompanionWarningKind
{
    WorkspaceCollision = 1,
    StuckSession = 2,
    RepeatedFailure = 3
}

public sealed record CompanionWarning(
    CompanionWarningKind Kind,
    string Subject,
    string Detail,
    DateTimeOffset DetectedAtUtc);

public sealed record DailyDigestReport(
    DateTimeOffset GeneratedAtUtc,
    DateTimeOffset WindowStartUtc,
    int ObservedEventsCount,
    IReadOnlyList<string> ActiveWorkstreams,
    IReadOnlyList<CommitmentRecord> OpenCommitments,
    IReadOnlyList<CommitmentRecord> ClosedCommitments,
    IReadOnlyList<CompanionWarning> Warnings,
    string StandUpMarkdown);

public static class CollisionDriftDetector
{
    public static IReadOnlyList<CompanionWarning> DetectCollisions(
        IReadOnlyList<SessionQueueItem> queue,
        DateTimeOffset nowUtc)
    {
        ArgumentNullException.ThrowIfNull(queue);

        Dictionary<string, List<SessionQueueItem>> bySubject = new(StringComparer.OrdinalIgnoreCase);
        foreach (SessionQueueItem item in queue)
        {
            if (item.State == SessionAttentionState.Idle || item.State == SessionAttentionState.Finished)
            {
                continue;
            }

            string? subject = ExtractSubjectKey(item.WindowTitle);
            if (string.IsNullOrWhiteSpace(subject))
            {
                continue;
            }

            if (!bySubject.TryGetValue(subject, out List<SessionQueueItem>? list))
            {
                list = [];
                bySubject[subject] = list;
            }

            list.Add(item);
        }

        List<CompanionWarning> warnings = [];
        foreach (KeyValuePair<string, List<SessionQueueItem>> pair in bySubject)
        {
            int distinctSessions = pair.Value
                .Select(static item => $"{item.ProcessName}:{item.Pid}:{item.WindowId}")
                .Distinct(StringComparer.OrdinalIgnoreCase)
                .Count();

            if (distinctSessions >= 2)
            {
                string processes = string.Join(
                    ", ",
                    pair.Value.Select(static item => $"{item.ProcessName}({item.Pid})").Distinct(StringComparer.OrdinalIgnoreCase));
                warnings.Add(new CompanionWarning(
                    CompanionWarningKind.WorkspaceCollision,
                    pair.Key,
                    $"{distinctSessions} active sessions are touching '{pair.Key}' simultaneously: {processes}.",
                    nowUtc));
            }
        }

        return warnings;
    }

    private static string? ExtractSubjectKey(string windowTitle)
    {
        if (string.IsNullOrWhiteSpace(windowTitle))
        {
            return null;
        }

        string[] separators = [" - ", " — ", " | ", ":"];
        string first = windowTitle.Trim();
        foreach (string separator in separators)
        {
            int idx = first.IndexOf(separator, StringComparison.Ordinal);
            if (idx > 0)
            {
                first = first[..idx].Trim();
                break;
            }
        }

        return first.Length >= 3 ? first : null;
    }
}

public static class StuckSessionDetector
{
    public static readonly TimeSpan DefaultStuckThreshold = TimeSpan.FromMinutes(5);

    public static IReadOnlyList<CompanionWarning> DetectStuckSessions(
        IReadOnlyList<SessionQueueItem> queue,
        TimeSpan? stuckThreshold = null,
        DateTimeOffset? nowUtc = null)
    {
        ArgumentNullException.ThrowIfNull(queue);
        TimeSpan threshold = stuckThreshold ?? DefaultStuckThreshold;
        DateTimeOffset referenceNow = nowUtc ?? DateTimeOffset.UtcNow;

        List<CompanionWarning> warnings = [];
        foreach (SessionQueueItem item in queue)
        {
            if (item.State is not (SessionAttentionState.WaitingForApproval
                or SessionAttentionState.WaitingForInput
                or SessionAttentionState.Failed))
            {
                continue;
            }

            TimeSpan age = referenceNow - item.ObservedAtUtc;
            if (age >= threshold)
            {
                warnings.Add(new CompanionWarning(
                    CompanionWarningKind.StuckSession,
                    item.WindowTitle,
                    $"Session '{item.ProcessName}' ({item.WindowTitle}) has been {item.State} for {(int)age.TotalMinutes}m: {item.Reason}",
                    referenceNow));
            }
        }

        return warnings;
    }

    public static IReadOnlyList<CompanionWarning> DetectRepeatedFailures(
        ITimelineStore timelineStore,
        TimeSpan? window = null,
        int minimumRepeats = 3,
        DateTimeOffset? nowUtc = null)
    {
        ArgumentNullException.ThrowIfNull(timelineStore);
        if (minimumRepeats <= 1)
        {
            throw new ArgumentOutOfRangeException(nameof(minimumRepeats), minimumRepeats, "minimumRepeats must be at least 2.");
        }

        DateTimeOffset referenceNow = nowUtc ?? DateTimeOffset.UtcNow;
        TimeSpan lookback = window ?? TimeSpan.FromMinutes(30);
        IReadOnlyList<TimelineEntry> recent = timelineStore.Recall(
            query: null,
            processName: null,
            sinceUtc: referenceNow - lookback,
            maxResults: 250);

        Dictionary<string, int> failureCounts = new(StringComparer.OrdinalIgnoreCase);
        HashSet<string> recovered = new(StringComparer.OrdinalIgnoreCase);

        foreach (TimelineEntry entry in recent)
        {
            string key = $"{entry.ProcessName}|{entry.WindowTitle}";
            if (recovered.Contains(key))
            {
                continue;
            }

            (SessionAttentionState state, _, _) = SessionStateClassifier.Classify(entry.WindowTitle, entry.RedactedText);
            if (state == SessionAttentionState.Finished)
            {
                _ = recovered.Add(key);
                continue;
            }

            if (state == SessionAttentionState.Failed)
            {
                failureCounts[key] = failureCounts.TryGetValue(key, out int current) ? current + 1 : 1;
            }
        }

        List<CompanionWarning> warnings = [];
        foreach (KeyValuePair<string, int> pair in failureCounts)
        {
            if (pair.Value >= minimumRepeats)
            {
                warnings.Add(new CompanionWarning(
                    CompanionWarningKind.RepeatedFailure,
                    pair.Key,
                    $"Observed {pair.Value} repeated failure signals in '{pair.Key}' within the last {(int)lookback.TotalMinutes}m without recovery.",
                    referenceNow));
            }
        }

        return warnings;
    }
}

public static class DailyDigestBuilder
{
    public static DailyDigestReport Build(
        ITimelineStore timelineStore,
        ICommitmentStore commitmentStore,
        IReadOnlyList<SessionQueueItem>? currentQueue = null,
        TimeSpan? lookback = null,
        DateTimeOffset? nowUtc = null)
    {
        ArgumentNullException.ThrowIfNull(timelineStore);
        ArgumentNullException.ThrowIfNull(commitmentStore);

        DateTimeOffset referenceNow = nowUtc ?? DateTimeOffset.UtcNow;
        TimeSpan window = lookback ?? TimeSpan.FromHours(24);
        DateTimeOffset windowStart = referenceNow - window;

        IReadOnlyList<TimelineEntry> recentEntries = timelineStore.Recall(
            query: null,
            processName: null,
            sinceUtc: windowStart,
            maxResults: 500);

        string[] workstreams = recentEntries
            .Select(static entry => !string.IsNullOrWhiteSpace(entry.Workstream) ? entry.Workstream! : entry.WindowTitle)
            .Where(static item => !string.IsNullOrWhiteSpace(item))
            .Distinct(StringComparer.OrdinalIgnoreCase)
            .Take(12)
            .ToArray();

        IReadOnlyList<CommitmentRecord> allCommitments = commitmentStore.List(includeClosed: true);
        CommitmentRecord[] openCommitments = allCommitments
            .Where(static item => item.Status == CommitmentStatus.Open)
            .ToArray();
        CommitmentRecord[] closedCommitments = allCommitments
            .Where(item => item.Status == CommitmentStatus.ClosedByObservation
                && item.ClosedAtUtc is DateTimeOffset closedAt
                && closedAt >= windowStart)
            .ToArray();

        List<CompanionWarning> warnings = [];
        if (currentQueue is not null && currentQueue.Count > 0)
        {
            warnings.AddRange(CollisionDriftDetector.DetectCollisions(currentQueue, referenceNow));
            warnings.AddRange(StuckSessionDetector.DetectStuckSessions(currentQueue, nowUtc: referenceNow));
        }

        warnings.AddRange(StuckSessionDetector.DetectRepeatedFailures(timelineStore, nowUtc: referenceNow));

        string markdown = FormatStandUp(
            referenceNow,
            recentEntries.Count,
            workstreams,
            closedCommitments,
            openCommitments,
            warnings);

        return new DailyDigestReport(
            referenceNow,
            windowStart,
            recentEntries.Count,
            workstreams,
            openCommitments,
            closedCommitments,
            warnings,
            markdown);
    }

    private static string FormatStandUp(
        DateTimeOffset nowUtc,
        int observedCount,
        string[] workstreams,
        CommitmentRecord[] closed,
        CommitmentRecord[] open,
        List<CompanionWarning> warnings)
    {
        StringBuilder builder = new();
        _ = builder.AppendLine(CultureInfo.InvariantCulture, $"# Daily Digest ({nowUtc:yyyy-MM-dd})");
        _ = builder.AppendLine(CultureInfo.InvariantCulture, $"Observed timeline events: {observedCount}");
        _ = builder.AppendLine();

        _ = builder.AppendLine("## Done");
        if (closed.Length == 0 && workstreams.Length == 0)
        {
            _ = builder.AppendLine("- No completed commitments or active workstreams recorded.");
        }
        else
        {
            foreach (CommitmentRecord item in closed)
            {
                _ = builder.AppendLine(CultureInfo.InvariantCulture, $"- Closed commitment for {item.Counterpart}: {item.TaskSummary}");
            }

            foreach (string workstream in workstreams.Take(5))
            {
                _ = builder.AppendLine(CultureInfo.InvariantCulture, $"- Worked on {workstream}");
            }
        }

        _ = builder.AppendLine();
        _ = builder.AppendLine("## Open Commitments");
        if (open.Length == 0)
        {
            _ = builder.AppendLine("- None.");
        }
        else
        {
            foreach (CommitmentRecord item in open)
            {
                string due = item.DueHint is null ? string.Empty : $" ({item.DueHint})";
                _ = builder.AppendLine(CultureInfo.InvariantCulture, $"- {item.Counterpart}{due}: {item.TaskSummary}");
            }
        }

        _ = builder.AppendLine();
        _ = builder.AppendLine("## Blockers & Warnings");
        if (warnings.Count == 0)
        {
            _ = builder.AppendLine("- None.");
        }
        else
        {
            foreach (CompanionWarning warning in warnings)
            {
                _ = builder.AppendLine(CultureInfo.InvariantCulture, $"- [{warning.Kind}] {warning.Detail}");
            }
        }

        return builder.ToString().TrimEnd();
    }
}
