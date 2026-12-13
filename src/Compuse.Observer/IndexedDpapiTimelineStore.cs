using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace Compuse.Observer;

public sealed class WindowTextDiffer
{
    private readonly Dictionary<string, string> _lastByWindow = new(StringComparer.OrdinalIgnoreCase);
    private readonly Lock _gate = new();

    public string ComputeDelta(uint pid, ulong windowId, string currentText)
    {
        string normalized = currentText ?? string.Empty;
        string key = $"{pid}:{windowId}";

        lock (_gate)
        {
            if (!_lastByWindow.TryGetValue(key, out string? previous))
            {
                _lastByWindow[key] = normalized;
                return normalized;
            }

            if (string.Equals(previous, normalized, StringComparison.Ordinal))
            {
                return string.Empty;
            }

            _lastByWindow[key] = normalized;

            if (normalized.StartsWith(previous, StringComparison.Ordinal))
            {
                return normalized[previous.Length..].Trim();
            }

            string[] prevLines = previous.Split('\n');
            string[] currLines = normalized.Split('\n');
            HashSet<string> prevSet = new(prevLines.Select(static line => line.Trim()), StringComparer.Ordinal);
            List<string> added = [];
            foreach (string line in currLines)
            {
                string trimmed = line.Trim();
                if (trimmed.Length > 0 && !prevSet.Contains(trimmed))
                {
                    added.Add(trimmed);
                }
            }

            return added.Count > 0 ? string.Join('\n', added) : normalized;
        }
    }
}

public sealed partial class IndexedDpapiTimelineStore : ITimelineStore
{
    private static readonly JsonSerializerOptions SerializerOptions = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase
    };

    private readonly Lock _gate = new();
    private readonly List<TimelineEntry> _entries = [];
    private readonly Dictionary<string, HashSet<int>> _invertedIndex = new(StringComparer.OrdinalIgnoreCase);
    private bool _loaded;

    public IndexedDpapiTimelineStore(string filePath)
    {
        if (string.IsNullOrWhiteSpace(filePath))
        {
            throw new ArgumentException("Timeline file path is required.", nameof(filePath));
        }

        FilePath = Path.GetFullPath(filePath);
    }

    public string FilePath { get; }

    public int EntryCount
    {
        get
        {
            lock (_gate)
            {
                EnsureLoaded();
                return _entries.Count;
            }
        }
    }

    public void Append(TimelineEntry entry)
    {
        ArgumentNullException.ThrowIfNull(entry);

        TimelineEntry safeEntry = entry with
        {
            WindowTitle = TextRedactor.Redact(entry.WindowTitle).RedactedText,
            RedactedText = TextRedactor.Redact(entry.RedactedText).RedactedText,
            Workstream = entry.Workstream is null ? null : TextRedactor.Redact(entry.Workstream).RedactedText,
            IsUntrustedScreenData = true
        };

        byte[] plaintext = Encoding.UTF8.GetBytes(JsonSerializer.Serialize(safeEntry, SerializerOptions));
        string line = Convert.ToBase64String(DpapiCrypto.Protect(plaintext));

        lock (_gate)
        {
            EnsureLoaded();
            string? directory = Path.GetDirectoryName(FilePath);
            if (!string.IsNullOrEmpty(directory))
            {
                _ = Directory.CreateDirectory(directory);
            }

            File.AppendAllText(FilePath, line + "\n", Encoding.ASCII);
            int slot = _entries.Count;
            _entries.Add(safeEntry);
            IndexEntry(slot, safeEntry);
        }
    }

    public IReadOnlyList<TimelineEntry> Recall(
        string? query = null,
        string? processName = null,
        DateTimeOffset? sinceUtc = null,
        int maxResults = 50)
    {
        if (maxResults <= 0)
        {
            throw new ArgumentOutOfRangeException(nameof(maxResults), maxResults, "maxResults must be positive.");
        }

        lock (_gate)
        {
            EnsureLoaded();

            if (string.IsNullOrWhiteSpace(query))
            {
                List<TimelineEntry> recent = [];
                for (int index = _entries.Count - 1; index >= 0 && recent.Count < maxResults; index--)
                {
                    TimelineEntry entry = _entries[index];
                    if (MatchesFilters(entry, processName, sinceUtc))
                    {
                        recent.Add(entry);
                    }
                }

                return recent;
            }

            string trimmedQuery = query.Trim();
            string[] queryTokens = Tokenize(trimmedQuery);
            Dictionary<int, double> scores = [];

            foreach (string token in queryTokens)
            {
                if (_invertedIndex.TryGetValue(token, out HashSet<int>? slots))
                {
                    double idf = Math.Log(1.0 + ((double)_entries.Count / (1.0 + slots.Count)));
                    foreach (int slot in slots)
                    {
                        scores[slot] = scores.TryGetValue(slot, out double current) ? current + idf : idf;
                    }
                }
            }

            for (int index = _entries.Count - 1; index >= 0; index--)
            {
                TimelineEntry entry = _entries[index];
                if (entry.RedactedText.Contains(trimmedQuery, StringComparison.OrdinalIgnoreCase)
                    || entry.WindowTitle.Contains(trimmedQuery, StringComparison.OrdinalIgnoreCase)
                    || (entry.Workstream?.Contains(trimmedQuery, StringComparison.OrdinalIgnoreCase) ?? false))
                {
                    scores[index] = scores.TryGetValue(index, out double current) ? current + 5.0 : 5.0;
                }
            }

            return scores
                .Where(pair => MatchesFilters(_entries[pair.Key], processName, sinceUtc))
                .OrderByDescending(static pair => pair.Value)
                .ThenByDescending(pair => _entries[pair.Key].ObservedAtUtc)
                .Take(maxResults)
                .Select(pair => _entries[pair.Key])
                .ToArray();
        }
    }

    public int PruneOlderThan(DateTimeOffset cutoffUtc)
    {
        lock (_gate)
        {
            EnsureLoaded();
            int before = _entries.Count;
            List<TimelineEntry> kept = _entries.Where(entry => entry.ObservedAtUtc >= cutoffUtc).ToList();
            int removed = before - kept.Count;
            if (removed == 0)
            {
                return 0;
            }

            _entries.Clear();
            _invertedIndex.Clear();

            StringBuilder output = new();
            for (int index = 0; index < kept.Count; index++)
            {
                TimelineEntry entry = kept[index];
                _entries.Add(entry);
                IndexEntry(index, entry);
                byte[] plaintext = Encoding.UTF8.GetBytes(JsonSerializer.Serialize(entry, SerializerOptions));
                _ = output.AppendLine(Convert.ToBase64String(DpapiCrypto.Protect(plaintext)));
            }

            string? directory = Path.GetDirectoryName(FilePath);
            if (!string.IsNullOrEmpty(directory))
            {
                _ = Directory.CreateDirectory(directory);
            }

            string tempPath = FilePath + ".tmp";
            File.WriteAllText(tempPath, output.ToString(), Encoding.ASCII);
            File.Move(tempPath, FilePath, overwrite: true);
            return removed;
        }
    }

    private void EnsureLoaded()
    {
        if (_loaded)
        {
            return;
        }

        _loaded = true;
        if (!File.Exists(FilePath))
        {
            return;
        }

        string[] lines = File.ReadAllLines(FilePath, Encoding.ASCII);
        foreach (string rawLine in lines)
        {
            string line = rawLine.Trim();
            if (line.Length == 0)
            {
                continue;
            }

            byte[] plaintext = DpapiCrypto.Unprotect(Convert.FromBase64String(line));
            TimelineEntry? entry = JsonSerializer.Deserialize<TimelineEntry>(plaintext, SerializerOptions);
            if (entry is null)
            {
                continue;
            }

            TimelineEntry safe = entry with { IsUntrustedScreenData = true };
            int slot = _entries.Count;
            _entries.Add(safe);
            IndexEntry(slot, safe);
        }
    }

    private void IndexEntry(int slot, TimelineEntry entry)
    {
        string combined = $"{entry.WindowTitle} {entry.Workstream} {entry.RedactedText}";
        foreach (string token in Tokenize(combined))
        {
            if (!_invertedIndex.TryGetValue(token, out HashSet<int>? slots))
            {
                slots = [];
                _invertedIndex[token] = slots;
            }

            _ = slots.Add(slot);
        }
    }

    private static bool MatchesFilters(TimelineEntry entry, string? processName, DateTimeOffset? sinceUtc)
    {
        if (sinceUtc is DateTimeOffset since && entry.ObservedAtUtc < since)
        {
            return false;
        }

        if (!string.IsNullOrWhiteSpace(processName)
            && !string.Equals(entry.ProcessName, processName.Trim(), StringComparison.OrdinalIgnoreCase))
        {
            return false;
        }

        return true;
    }

    private static string[] Tokenize(string text)
    {
        if (string.IsNullOrWhiteSpace(text))
        {
            return [];
        }

        HashSet<string> tokens = new(StringComparer.OrdinalIgnoreCase);
        foreach (Match match in WordTokenRegex().Matches(text))
        {
            if (match.Value.Length >= 2)
            {
                _ = tokens.Add(match.Value);
            }
        }

        return tokens.ToArray();
    }

    [GeneratedRegex(@"[a-zA-Z0-9_\-]+", RegexOptions.CultureInvariant)]
    private static partial Regex WordTokenRegex();
}
