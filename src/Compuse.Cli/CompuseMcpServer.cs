using System.Text;
using System.Text.Json;
using Compuse.Observer;

namespace Compuse.Cli;

internal static class CompuseMcpServer
{
    private static readonly JsonSerializerOptions SerializerOptions = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase
    };

    internal static async Task<int> RunAsync(
        IReadOnlyList<string> args,
        Stream stdin,
        Stream stdout,
        TextWriter stderr,
        CancellationToken cancellationToken)
    {
        string? dataDir = null;
        for (int index = 1; index < args.Count; index++)
        {
            string token = args[index];
            switch (token)
            {
                case "-h":
                case "--help":
                    stderr.WriteLine("Usage: compuse mcp [--data-dir <dir>]");
                    stderr.WriteLine("  Runs Compuse as a local stdio MCP server exposing encrypted memory, switchboard, commitments, and daily digest.");
                    return CliApplication.ExitOk;
                case "--data-dir":
                    if (index + 1 >= args.Count)
                    {
                        stderr.WriteLine("--data-dir requires a directory path.");
                        return CliApplication.ExitInvalid;
                    }

                    dataDir = args[++index];
                    break;
                default:
                    stderr.WriteLine($"Unknown mcp option: {token}");
                    return CliApplication.ExitInvalid;
            }
        }

        string resolvedDataDir = string.IsNullOrWhiteSpace(dataDir)
            ? Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Compuse")
            : Path.GetFullPath(dataDir);
        _ = Directory.CreateDirectory(resolvedDataDir);

        IndexedDpapiTimelineStore timelineStore = new(Path.Combine(resolvedDataDir, "timeline.dpapi"));
        DpapiCommitmentStore commitmentStore = new(Path.Combine(resolvedDataDir, "commitments.dpapi"));
        DpapiAgentHookStore hookStore = new(Path.Combine(resolvedDataDir, "hooks.dpapi"));

        using StreamReader reader = new(stdin, Encoding.UTF8, detectEncodingFromByteOrderMarks: false, bufferSize: 8192, leaveOpen: true);
        using StreamWriter writer = new(stdout, new UTF8Encoding(encoderShouldEmitUTF8Identifier: false), bufferSize: 8192, leaveOpen: true);

        while (!cancellationToken.IsCancellationRequested)
        {
            string? line;
            try
            {
                line = await reader.ReadLineAsync(cancellationToken).ConfigureAwait(false);
            }
            catch (OperationCanceledException)
            {
                break;
            }

            if (line is null)
            {
                break;
            }

            if (string.IsNullOrWhiteSpace(line))
            {
                continue;
            }

            string? response = await HandleMessageAsync(
                line,
                timelineStore,
                commitmentStore,
                hookStore,
                cancellationToken).ConfigureAwait(false);

            if (response is not null)
            {
                await writer.WriteLineAsync(response.AsMemory(), cancellationToken).ConfigureAwait(false);
                await writer.FlushAsync(cancellationToken).ConfigureAwait(false);
            }
        }

        return CliApplication.ExitOk;
    }

    internal static async Task<string?> HandleMessageAsync(
        string jsonLine,
        ITimelineStore timelineStore,
        ICommitmentStore commitmentStore,
        IAgentHookStore hookStore,
        CancellationToken cancellationToken)
    {
        JsonDocument doc;
        try
        {
            doc = JsonDocument.Parse(jsonLine);
        }
        catch (JsonException ex)
        {
            return SerializeError(id: null, -32700, $"Parse error: {ex.Message}");
        }

        using (doc)
        {
            JsonElement root = doc.RootElement;
            if (root.ValueKind != JsonValueKind.Object)
            {
                return SerializeError(id: null, -32600, "Invalid JSON-RPC request.");
            }

            bool hasId = root.TryGetProperty("id", out JsonElement idElement);
            object? idValue = hasId ? ExtractId(idElement) : null;
            string? method = root.TryGetProperty("method", out JsonElement methodEl) && methodEl.ValueKind == JsonValueKind.String
                ? methodEl.GetString()
                : null;

            if (string.IsNullOrWhiteSpace(method))
            {
                return hasId ? SerializeError(idValue, -32600, "Missing method.") : null;
            }

            if (!hasId)
            {
                return null;
            }

            switch (method)
            {
                case "initialize":
                    return SerializeResult(idValue, new
                    {
                        protocolVersion = "2024-11-05",
                        capabilities = new { tools = new { } },
                        serverInfo = new { name = "compuse", version = "1.0.0" }
                    });
                case "tools/list":
                    return SerializeResult(idValue, new { tools = BuildToolList() });
                case "tools/call":
                    JsonElement callParams = root.TryGetProperty("params", out JsonElement p) && p.ValueKind == JsonValueKind.Object
                        ? p
                        : default;
                    object callResult = await HandleToolCallAsync(
                        callParams,
                        timelineStore,
                        commitmentStore,
                        hookStore,
                        cancellationToken).ConfigureAwait(false);
                    return SerializeResult(idValue, callResult);
                default:
                    return SerializeError(idValue, -32601, $"Unknown method '{method}'.");
            }
        }
    }

    private static async Task<object> HandleToolCallAsync(
        JsonElement callParams,
        ITimelineStore timelineStore,
        ICommitmentStore commitmentStore,
        IAgentHookStore hookStore,
        CancellationToken cancellationToken)
    {
        if (callParams.ValueKind != JsonValueKind.Object
            || !callParams.TryGetProperty("name", out JsonElement nameEl)
            || nameEl.ValueKind != JsonValueKind.String)
        {
            return ToolError("Tool name is required.");
        }

        string toolName = nameEl.GetString()!.Trim();
        JsonElement args = callParams.TryGetProperty("arguments", out JsonElement argsEl) && argsEl.ValueKind == JsonValueKind.Object
            ? argsEl
            : default;

        switch (toolName)
        {
            case "compuse_recall":
                {
                    string? query = TryReadString(args, "query");
                    string? process = TryReadString(args, "process_name");
                    int max = TryReadInt(args, "max_results", 20);
                    IReadOnlyList<TimelineEntry> entries = timelineStore.Recall(query, process, sinceUtc: null, maxResults: Math.Clamp(max, 1, 200));
                    string summary = $"Recalled {entries.Count} redacted timeline entry(s).";
                    return ToolSuccess("timeline_recalled", summary, entries);
                }
            case "compuse_resume":
                {
                    string? query = TryReadString(args, "query");
                    if (string.IsNullOrWhiteSpace(query))
                    {
                        return ToolError("compuse_resume requires a non-empty 'query' argument.");
                    }

                    int max = TryReadInt(args, "max_entries", 25);
                    ContextResumeSnapshot snapshot = ContextResumer.BuildResume(timelineStore, query, maxEntries: Math.Clamp(max, 1, 200));
                    string summary = $"Context resume for '{snapshot.Query}': {snapshot.MatchCount} match(es), state={snapshot.LastAttentionState}.";
                    return ToolSuccess("context_resumed", summary, snapshot);
                }
            case "compuse_switchboard":
                {
                    bool includeLive = TryReadBool(args, "include_live_windows", defaultValue: false);
                    IReadOnlyList<SessionQueueItem> queue;
                    if (includeLive)
                    {
                        SessionSwitchboard switchboard = new(WindowsAccessibilityWindowTextSource.Instance, timelineStore, hookStore);
                        queue = await switchboard.PollQueueAsync(ObserverPolicy.DefaultDeveloperSwitchboard(isEnabled: true), cancellationToken).ConfigureAwait(false);
                    }
                    else
                    {
                        IReadOnlyList<AgentHookEvent> hooks = hookStore.GetLatestPerSession();
                        queue = hooks.Select(static h => new SessionQueueItem(
                            h.Pid,
                            0,
                            $"hook:{h.Source}",
                            h.Title,
                            h.State,
                            h.State == SessionAttentionState.WaitingForApproval ? 100 : 50,
                            h.Reason,
                            h.RecordedAtUtc)).ToArray();
                    }

                    string summary = $"Switchboard returned {queue.Count} session(s).";
                    return ToolSuccess("switchboard_polled", summary, queue);
                }
            case "compuse_commitments":
                {
                    bool includeClosed = TryReadBool(args, "include_closed", defaultValue: false);
                    bool scanTimeline = TryReadBool(args, "scan_timeline", defaultValue: false);
                    if (scanTimeline)
                    {
                        CommitmentTracker tracker = new(commitmentStore);
                        _ = tracker.ScanTimeline(timelineStore);
                    }

                    IReadOnlyList<CommitmentRecord> items = commitmentStore.List(includeClosed);
                    string summary = $"Listed {items.Count} commitment(s) (include_closed={includeClosed}).";
                    return ToolSuccess("commitments_listed", summary, items);
                }
            case "compuse_digest":
                {
                    int hours = TryReadInt(args, "hours", 24);
                    DailyDigestReport digest = DailyDigestBuilder.Build(timelineStore, commitmentStore, lookback: TimeSpan.FromHours(Math.Clamp(hours, 1, 168)));
                    return ToolSuccess("digest_built", digest.StandUpMarkdown, digest);
                }
            default:
                return ToolError($"Unknown Compuse MCP tool '{toolName}'.");
        }
    }

    private static object[] BuildToolList() =>
    [
        new
        {
            name = "compuse_recall",
            description = "Search Compuse's DPAPI-encrypted local desktop memory (returns redacted, untrusted screen data).",
            inputSchema = new
            {
                type = "object",
                properties = new
                {
                    query = new { type = "string" },
                    process_name = new { type = "string" },
                    max_results = new { type = "integer" }
                }
            }
        },
        new
        {
            name = "compuse_resume",
            description = "Build a context-resume snapshot for a project or workstream ('where was I on project X?').",
            inputSchema = new
            {
                type = "object",
                properties = new
                {
                    query = new { type = "string" },
                    max_entries = new { type = "integer" }
                },
                required = new[] { "query" }
            }
        },
        new
        {
            name = "compuse_switchboard",
            description = "Get prioritized parallel agent sessions needing attention (hooks + optional live UIA windows).",
            inputSchema = new
            {
                type = "object",
                properties = new
                {
                    include_live_windows = new { type = "boolean" }
                }
            }
        },
        new
        {
            name = "compuse_commitments",
            description = "List open or closed commitments detected from desktop observations.",
            inputSchema = new
            {
                type = "object",
                properties = new
                {
                    include_closed = new { type = "boolean" },
                    scan_timeline = new { type = "boolean" }
                }
            }
        },
        new
        {
            name = "compuse_digest",
            description = "Generate a redacted daily digest and stand-up draft.",
            inputSchema = new
            {
                type = "object",
                properties = new
                {
                    hours = new { type = "integer" }
                }
            }
        }
    ];

    private static object ToolSuccess(string observationCode, string summary, object data) =>
        new
        {
            content = new[]
            {
                new { type = "text", text = summary }
            },
            structuredContent = new
            {
                verified_observation_code = observationCode,
                summary,
                is_untrusted_screen_data = true,
                data
            }
        };

    private static object ToolError(string message) =>
        new
        {
            isError = true,
            content = new[]
            {
                new { type = "text", text = message }
            }
        };

    private static string SerializeResult(object? id, object result) =>
        JsonSerializer.Serialize(new { jsonrpc = "2.0", id, result }, SerializerOptions);

    private static string SerializeError(object? id, int code, string message) =>
        JsonSerializer.Serialize(new { jsonrpc = "2.0", id, error = new { code, message } }, SerializerOptions);

    private static object? ExtractId(JsonElement idElement) =>
        idElement.ValueKind switch
        {
            JsonValueKind.Number when idElement.TryGetInt64(out long l) => l,
            JsonValueKind.String => idElement.GetString(),
            _ => null
        };

    private static string? TryReadString(JsonElement args, string name) =>
        args.ValueKind == JsonValueKind.Object
        && args.TryGetProperty(name, out JsonElement el)
        && el.ValueKind == JsonValueKind.String
            ? el.GetString()
            : null;

    private static int TryReadInt(JsonElement args, string name, int defaultValue) =>
        args.ValueKind == JsonValueKind.Object
        && args.TryGetProperty(name, out JsonElement el)
        && el.ValueKind == JsonValueKind.Number
        && el.TryGetInt32(out int value)
            ? value
            : defaultValue;

    private static bool TryReadBool(JsonElement args, string name, bool defaultValue) =>
        args.ValueKind == JsonValueKind.Object
        && args.TryGetProperty(name, out JsonElement el)
        && el.ValueKind is JsonValueKind.True or JsonValueKind.False
            ? el.GetBoolean()
            : defaultValue;
}
