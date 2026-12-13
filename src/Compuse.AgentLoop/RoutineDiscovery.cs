using System.Text;
using Compuse.Contracts;

namespace Compuse.AgentLoop;

public sealed record RoutineCandidate(
    string SuggestedId,
    string Signature,
    int OccurrenceCount,
    IReadOnlyList<string> StepSummaries,
    bool ContainsExternalEffect);

public static class RoutineDiscoveryEngine
{
    public static IReadOnlyList<RoutineCandidate> Discover(
        IReadOnlyList<TraceDatasetRecord> records,
        int minimumOccurrences = 2)
    {
        ArgumentNullException.ThrowIfNull(records);
        if (minimumOccurrences <= 1)
        {
            throw new ArgumentOutOfRangeException(nameof(minimumOccurrences), minimumOccurrences, "minimumOccurrences must be at least 2.");
        }

        Dictionary<string, List<TraceDatasetRecord>> byRun = new(StringComparer.OrdinalIgnoreCase);
        foreach (TraceDatasetRecord record in records)
        {
            if (!byRun.TryGetValue(record.CorrelationId, out List<TraceDatasetRecord>? runSteps))
            {
                runSteps = [];
                byRun[record.CorrelationId] = runSteps;
            }

            runSteps.Add(record);
        }

        Dictionary<string, (int Count, string[] Summaries, bool HasExternal)> patterns = new(StringComparer.OrdinalIgnoreCase);
        foreach (List<TraceDatasetRecord> run in byRun.Values)
        {
            TraceDatasetRecord[] ordered = run.OrderBy(static step => step.StepIndex).ToArray();
            if (ordered.Length < 2 || ordered.Any(static step => step.Outcome != OperationOutcome.Committed))
            {
                continue;
            }

            string[] summaries = ordered.Select(static step => step.ActionSummary.Trim()).ToArray();
            string signature = string.Join(" -> ", ordered.Select(static step => $"{step.ActionSummary.Trim()}[{step.Risk}]"));
            bool hasExternal = ordered.Any(static step => step.Risk == AgentActionRisk.ExternalEffect);

            if (patterns.TryGetValue(signature, out (int Count, string[] Summaries, bool HasExternal) existing))
            {
                patterns[signature] = (existing.Count + 1, existing.Summaries, existing.HasExternal || hasExternal);
            }
            else
            {
                patterns[signature] = (1, summaries, hasExternal);
            }
        }

        List<RoutineCandidate> candidates = [];
        int index = 1;
        foreach (KeyValuePair<string, (int Count, string[] Summaries, bool HasExternal)> pair in patterns
            .Where(item => item.Value.Count >= minimumOccurrences)
            .OrderByDescending(static item => item.Value.Count)
            .ThenBy(static item => item.Key, StringComparer.OrdinalIgnoreCase))
        {
            string slug = BuildSlug(pair.Value.Summaries[0], index++);
            candidates.Add(new RoutineCandidate(
                slug,
                pair.Key,
                pair.Value.Count,
                pair.Value.Summaries,
                pair.Value.HasExternal));
        }

        return candidates;
    }

    private static string BuildSlug(string firstSummary, int ordinal)
    {
        StringBuilder builder = new("routine-");
        int charsAdded = 0;
        foreach (char ch in firstSummary.ToLowerInvariant())
        {
            if (char.IsLetterOrDigit(ch))
            {
                _ = builder.Append(ch);
                charsAdded++;
            }
            else if (charsAdded > 0 && builder[^1] != '-')
            {
                _ = builder.Append('-');
                charsAdded++;
            }

            if (charsAdded >= 24)
            {
                break;
            }
        }

        string trimmed = builder.ToString().TrimEnd('-');
        return $"{trimmed}-{ordinal}";
    }
}
