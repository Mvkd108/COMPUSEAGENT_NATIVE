using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace Compuse.Observer;

public enum CommitmentStatus
{
    Open = 1,
    ClosedByObservation = 2
}

public sealed record CommitmentRecord(
    Guid Id,
    string Owner,
    string Counterpart,
    string TaskSummary,
    string? ArtifactReference,
    string? DueHint,
    string SourceProcess,
    string SourceWindowTitle,
    CommitmentStatus Status,
    DateTimeOffset DetectedAtUtc,
    DateTimeOffset? ClosedAtUtc = null,
    string? ClosureEvidence = null,
    bool IsUntrustedScreenData = true);

public interface ICommitmentStore
{
    public void Upsert(CommitmentRecord record);

    public IReadOnlyList<CommitmentRecord> List(bool includeClosed = false);
}

public sealed class DpapiCommitmentStore : ICommitmentStore
{
    private static readonly JsonSerializerOptions SerializerOptions = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase
    };

    private readonly Lock _gate = new();

    public DpapiCommitmentStore(string filePath)
    {
        if (string.IsNullOrWhiteSpace(filePath))
        {
            throw new ArgumentException("Commitment store file path is required.", nameof(filePath));
        }

        FilePath = Path.GetFullPath(filePath);
    }

    public string FilePath { get; }

    public void Upsert(CommitmentRecord record)
    {
        ArgumentNullException.ThrowIfNull(record);

        CommitmentRecord safe = record with
        {
            Owner = TextRedactor.Redact(record.Owner).RedactedText,
            Counterpart = TextRedactor.Redact(record.Counterpart).RedactedText,
            TaskSummary = TextRedactor.Redact(record.TaskSummary).RedactedText,
            ArtifactReference = record.ArtifactReference is null ? null : TextRedactor.Redact(record.ArtifactReference).RedactedText,
            DueHint = record.DueHint is null ? null : TextRedactor.Redact(record.DueHint).RedactedText,
            SourceWindowTitle = TextRedactor.Redact(record.SourceWindowTitle).RedactedText,
            ClosureEvidence = record.ClosureEvidence is null ? null : TextRedactor.Redact(record.ClosureEvidence).RedactedText,
            IsUntrustedScreenData = true
        };

        byte[] plaintext = Encoding.UTF8.GetBytes(JsonSerializer.Serialize(safe, SerializerOptions));
        byte[] ciphertext = DpapiCrypto.Protect(plaintext);
        string line = Convert.ToBase64String(ciphertext);

        lock (_gate)
        {
            string? directory = Path.GetDirectoryName(FilePath);
            if (!string.IsNullOrEmpty(directory))
            {
                _ = Directory.CreateDirectory(directory);
            }

            File.AppendAllText(FilePath, line + "\n", Encoding.ASCII);
        }
    }

    public IReadOnlyList<CommitmentRecord> List(bool includeClosed = false)
    {
        string[] lines;
        lock (_gate)
        {
            if (!File.Exists(FilePath))
            {
                return [];
            }

            lines = File.ReadAllLines(FilePath, Encoding.ASCII);
        }

        Dictionary<Guid, CommitmentRecord> latest = [];
        foreach (string rawLine in lines)
        {
            string line = rawLine.Trim();
            if (line.Length == 0)
            {
                continue;
            }

            byte[] ciphertext = Convert.FromBase64String(line);
            byte[] plaintext = DpapiCrypto.Unprotect(ciphertext);
            CommitmentRecord? item = JsonSerializer.Deserialize<CommitmentRecord>(plaintext, SerializerOptions);
            if (item is null)
            {
                continue;
            }

            latest[item.Id] = item with { IsUntrustedScreenData = true };
        }

        IEnumerable<CommitmentRecord> query = latest.Values;
        if (!includeClosed)
        {
            query = query.Where(static item => item.Status == CommitmentStatus.Open);
        }

        return query
            .OrderByDescending(static item => item.DetectedAtUtc)
            .ToArray();
    }
}

public static partial class CommitmentDetector
{
    private static readonly string[] RequestMarkers =
    [
        "need it by",
        "need this by",
        "can you ",
        "could you ",
        "please send",
        "cut this to",
        "i'll send",
        "i will send",
        "i'll deliver",
        "i will deliver",
        "will have it ready",
        "promised to"
    ];

    private static readonly string[] ClosureMarkers =
    [
        "sent the finished",
        "here is the finished",
        "here's the finished",
        "attached the final",
        "uploaded the final",
        "delivered the",
        "done and sent",
        "merged and deployed",
        "final video sent"
    ];

    public static bool IsClosureObservation(string redactedText)
    {
        if (string.IsNullOrWhiteSpace(redactedText))
        {
            return false;
        }

        foreach (string marker in ClosureMarkers)
        {
            if (redactedText.Contains(marker, StringComparison.OrdinalIgnoreCase))
            {
                return true;
            }
        }

        return false;
    }

    public static CommitmentRecord? TryDetect(TimelineEntry entry)
    {
        ArgumentNullException.ThrowIfNull(entry);
        string safeText = TextRedactor.Redact(entry.RedactedText).RedactedText;
        if (string.IsNullOrWhiteSpace(safeText) || IsClosureObservation(safeText))
        {
            return null;
        }

        bool matched = false;
        foreach (string marker in RequestMarkers)
        {
            if (safeText.Contains(marker, StringComparison.OrdinalIgnoreCase))
            {
                matched = true;
                break;
            }
        }

        if (!matched)
        {
            return null;
        }

        string safeTitle = TextRedactor.Redact(entry.WindowTitle).RedactedText;
        Match dueMatch = DueHintRegex().Match(safeText);
        string? dueHint = dueMatch.Success ? dueMatch.Value.Trim() : null;

        Match artifactMatch = ArtifactRegex().Match(safeText);
        string? artifact = artifactMatch.Success ? artifactMatch.Value.Trim() : null;

        string summary = safeText.Replace('\r', ' ').Replace('\n', ' ').Trim();
        if (summary.Length > 200)
        {
            summary = summary[..200];
        }

        string counterpart = string.IsNullOrWhiteSpace(safeTitle) ? entry.ProcessName : safeTitle;

        return new CommitmentRecord(
            Guid.NewGuid(),
            Owner: "you",
            Counterpart: counterpart,
            TaskSummary: summary,
            ArtifactReference: artifact,
            DueHint: dueHint,
            SourceProcess: entry.ProcessName,
            SourceWindowTitle: safeTitle,
            Status: CommitmentStatus.Open,
            DetectedAtUtc: entry.ObservedAtUtc,
            ClosedAtUtc: null,
            ClosureEvidence: null,
            IsUntrustedScreenData: true);
    }

    [GeneratedRegex(@"\bby\s+(?:today|tomorrow|eod|end of day|monday|tuesday|wednesday|thursday|friday|saturday|sunday|\d{4}-\d{2}-\d{2})\b", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex DueHintRegex();

    [GeneratedRegex(@"(?:https?://[^\s""'<>]+|\b[\w\-]+\.(?:mp4|mov|mkv|pdf|docx|xlsx|pptx|zip|png|jpg)\b)", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex ArtifactRegex();
}

public sealed class CommitmentTracker
{
    private readonly ICommitmentStore _store;

    public CommitmentTracker(ICommitmentStore store)
    {
        ArgumentNullException.ThrowIfNull(store);
        _store = store;
    }

    public CommitmentRecord? ProcessEntry(TimelineEntry entry)
    {
        ArgumentNullException.ThrowIfNull(entry);
        string safeText = TextRedactor.Redact(entry.RedactedText).RedactedText;
        string safeTitle = TextRedactor.Redact(entry.WindowTitle).RedactedText;

        if (CommitmentDetector.IsClosureObservation(safeText))
        {
            IReadOnlyList<CommitmentRecord> openCommitments = _store.List(includeClosed: false);
            CommitmentRecord? matching = openCommitments.FirstOrDefault(item =>
                string.Equals(item.SourceWindowTitle, safeTitle, StringComparison.OrdinalIgnoreCase)
                || string.Equals(item.Counterpart, safeTitle, StringComparison.OrdinalIgnoreCase));

            if (matching is not null)
            {
                string evidence = safeText.Replace('\r', ' ').Replace('\n', ' ').Trim();
                if (evidence.Length > 200)
                {
                    evidence = evidence[..200];
                }

                CommitmentRecord closed = matching with
                {
                    Status = CommitmentStatus.ClosedByObservation,
                    ClosedAtUtc = entry.ObservedAtUtc,
                    ClosureEvidence = evidence,
                    IsUntrustedScreenData = true
                };
                _store.Upsert(closed);
                return closed;
            }

            return null;
        }

        CommitmentRecord? detected = CommitmentDetector.TryDetect(entry);
        if (detected is null)
        {
            return null;
        }

        IReadOnlyList<CommitmentRecord> existingOpen = _store.List(includeClosed: false);
        bool duplicate = existingOpen.Any(item =>
            string.Equals(item.SourceWindowTitle, detected.SourceWindowTitle, StringComparison.OrdinalIgnoreCase)
            && string.Equals(item.TaskSummary, detected.TaskSummary, StringComparison.OrdinalIgnoreCase));

        if (duplicate)
        {
            return null;
        }

        _store.Upsert(detected);
        return detected;
    }

    public IReadOnlyList<CommitmentRecord> ScanTimeline(
        ITimelineStore timelineStore,
        DateTimeOffset? sinceUtc = null,
        int maxEntries = 200)
    {
        ArgumentNullException.ThrowIfNull(timelineStore);
        IReadOnlyList<TimelineEntry> recalled = timelineStore.Recall(
            query: null,
            processName: null,
            sinceUtc: sinceUtc,
            maxResults: maxEntries);

        List<CommitmentRecord> updated = [];
        for (int index = recalled.Count - 1; index >= 0; index--)
        {
            CommitmentRecord? result = ProcessEntry(recalled[index]);
            if (result is not null)
            {
                updated.Add(result);
            }
        }

        return updated;
    }
}
