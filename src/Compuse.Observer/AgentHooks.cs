using System.Text;
using System.Text.Json;

namespace Compuse.Observer;

public sealed record AgentHookEvent
{
    public AgentHookEvent(
        string sessionId,
        string source,
        uint pid,
        string title,
        SessionAttentionState state,
        string reason,
        string? workstream,
        DateTimeOffset recordedAtUtc)
    {
        if (string.IsNullOrWhiteSpace(sessionId))
        {
            throw new ArgumentException("Session id is required.", nameof(sessionId));
        }

        if (string.IsNullOrWhiteSpace(source))
        {
            throw new ArgumentException("Hook source is required.", nameof(source));
        }

        if (!Enum.IsDefined(state))
        {
            throw new ArgumentOutOfRangeException(nameof(state), state, "Attention state must be a defined value.");
        }

        SessionId = sessionId.Trim();
        Source = source.Trim();
        Pid = pid;
        Title = string.IsNullOrWhiteSpace(title) ? SessionId : title.Trim();
        State = state;
        Reason = string.IsNullOrWhiteSpace(reason) ? state.ToString() : reason.Trim();
        Workstream = string.IsNullOrWhiteSpace(workstream) ? null : workstream.Trim();
        RecordedAtUtc = recordedAtUtc;
    }

    public string SessionId { get; }

    public string Source { get; }

    public uint Pid { get; }

    public string Title { get; }

    public SessionAttentionState State { get; }

    public string Reason { get; }

    public string? Workstream { get; }

    public DateTimeOffset RecordedAtUtc { get; }
}

public interface IAgentHookStore
{
    public void Record(AgentHookEvent hookEvent);

    public IReadOnlyList<AgentHookEvent> GetLatestPerSession(
        TimeSpan? maxAge = null,
        DateTimeOffset? nowUtc = null);
}

public sealed class DpapiAgentHookStore : IAgentHookStore
{
    private static readonly JsonSerializerOptions SerializerOptions = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase
    };

    private readonly Lock _gate = new();

    public DpapiAgentHookStore(string filePath)
    {
        if (string.IsNullOrWhiteSpace(filePath))
        {
            throw new ArgumentException("Hook store file path is required.", nameof(filePath));
        }

        FilePath = Path.GetFullPath(filePath);
    }

    public string FilePath { get; }

    public void Record(AgentHookEvent hookEvent)
    {
        ArgumentNullException.ThrowIfNull(hookEvent);

        AgentHookEvent safeEvent = new(
            hookEvent.SessionId,
            hookEvent.Source,
            hookEvent.Pid,
            TextRedactor.Redact(hookEvent.Title).RedactedText,
            hookEvent.State,
            TextRedactor.Redact(hookEvent.Reason).RedactedText,
            hookEvent.Workstream is null ? null : TextRedactor.Redact(hookEvent.Workstream).RedactedText,
            hookEvent.RecordedAtUtc);

        byte[] plaintext = Encoding.UTF8.GetBytes(JsonSerializer.Serialize(safeEvent, SerializerOptions));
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

    public IReadOnlyList<AgentHookEvent> GetLatestPerSession(
        TimeSpan? maxAge = null,
        DateTimeOffset? nowUtc = null)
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

        DateTimeOffset referenceNow = nowUtc ?? DateTimeOffset.UtcNow;
        Dictionary<string, AgentHookEvent> latest = new(StringComparer.OrdinalIgnoreCase);

        foreach (string rawLine in lines)
        {
            string line = rawLine.Trim();
            if (line.Length == 0)
            {
                continue;
            }

            byte[] ciphertext = Convert.FromBase64String(line);
            byte[] plaintext = DpapiCrypto.Unprotect(ciphertext);
            AgentHookEvent? item = JsonSerializer.Deserialize<AgentHookEvent>(plaintext, SerializerOptions);
            if (item is null)
            {
                continue;
            }

            if (maxAge is TimeSpan limit && referenceNow - item.RecordedAtUtc > limit)
            {
                continue;
            }

            if (!latest.TryGetValue(item.SessionId, out AgentHookEvent? existing)
                || item.RecordedAtUtc >= existing.RecordedAtUtc)
            {
                latest[item.SessionId] = item;
            }
        }

        return latest.Values
            .OrderByDescending(static item => item.RecordedAtUtc)
            .ToArray();
    }
}
