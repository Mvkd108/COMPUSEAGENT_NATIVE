using System.Text.Json;

namespace Compuse.AgentLoop;

public sealed record TaskCapabilityScope
{
    private static readonly string[] PathArgumentKeys =
    [
        "path",
        "file",
        "filepath",
        "file_path",
        "source",
        "destination",
        "target_path",
        "directory",
        "dir"
    ];

    public TaskCapabilityScope(
        IEnumerable<string>? allowedMcpServers = null,
        IEnumerable<string>? allowedMcpTools = null,
        IEnumerable<string>? allowedPathPrefixes = null,
        bool escalateExternalAfterUntrustedRead = true)
    {
        AllowedMcpServers = allowedMcpServers is null
            ? null
            : new HashSet<string>(
                allowedMcpServers.Where(static s => !string.IsNullOrWhiteSpace(s)).Select(static s => s.Trim()),
                StringComparer.OrdinalIgnoreCase);

        AllowedMcpTools = allowedMcpTools is null
            ? null
            : new HashSet<string>(
                allowedMcpTools.Where(static s => !string.IsNullOrWhiteSpace(s)).Select(static s => s.Trim()),
                StringComparer.OrdinalIgnoreCase);

        AllowedPathPrefixes = allowedPathPrefixes?
            .Where(static p => !string.IsNullOrWhiteSpace(p))
            .Select(static p => NormalizePrefix(p))
            .ToArray();

        EscalateExternalAfterUntrustedRead = escalateExternalAfterUntrustedRead;
    }

    public IReadOnlySet<string>? AllowedMcpServers { get; }

    public IReadOnlySet<string>? AllowedMcpTools { get; }

    public IReadOnlyList<string>? AllowedPathPrefixes { get; }

    public bool EscalateExternalAfterUntrustedRead { get; }

    public (bool Allowed, string? DenialReason) Evaluate(AgentPlanStep step)
    {
        ArgumentNullException.ThrowIfNull(step);
        if (step.McpTool is null)
        {
            return (true, null);
        }

        McpToolCall call = step.McpTool;
        if (AllowedMcpServers is not null && !AllowedMcpServers.Contains(call.ServerName))
        {
            return (false, $"MCP server '{call.ServerName}' is outside the task capability scope.");
        }

        if (AllowedMcpTools is not null)
        {
            string qualified = $"{call.ServerName}/{call.ToolName}";
            if (!AllowedMcpTools.Contains(qualified) && !AllowedMcpTools.Contains(call.ToolName))
            {
                return (false, $"MCP tool '{qualified}' is outside the task capability scope.");
            }
        }

        if (AllowedPathPrefixes is not null && AllowedPathPrefixes.Count > 0)
        {
            (bool pathOk, string? badPath) = ValidatePathArguments(call.ArgumentsJson, AllowedPathPrefixes);
            if (!pathOk)
            {
                return (false, $"Path argument '{badPath}' escapes the allowed task path scope.");
            }
        }

        return (true, null);
    }

    private static (bool Allowed, string? ViolatingPath) ValidatePathArguments(
        string argumentsJson,
        IReadOnlyList<string> allowedPrefixes)
    {
        try
        {
            using JsonDocument doc = JsonDocument.Parse(argumentsJson);
            if (doc.RootElement.ValueKind != JsonValueKind.Object)
            {
                return (true, null);
            }

            foreach (JsonProperty prop in doc.RootElement.EnumerateObject())
            {
                if (prop.Value.ValueKind != JsonValueKind.String)
                {
                    continue;
                }

                if (!PathArgumentKeys.Contains(prop.Name, StringComparer.OrdinalIgnoreCase))
                {
                    continue;
                }

                string? rawPath = prop.Value.GetString();
                if (string.IsNullOrWhiteSpace(rawPath))
                {
                    continue;
                }

                string full = Path.GetFullPath(rawPath);
                bool permitted = allowedPrefixes.Any(prefix =>
                    full.Equals(prefix.TrimEnd(Path.DirectorySeparatorChar), StringComparison.OrdinalIgnoreCase)
                    || full.StartsWith(prefix, StringComparison.OrdinalIgnoreCase));

                if (!permitted)
                {
                    return (false, rawPath);
                }
            }

            return (true, null);
        }
        catch (Exception)
        {
            return (false, "(unparseable arguments)");
        }
    }

    private static string NormalizePrefix(string path)
    {
        string full = Path.GetFullPath(path.Trim());
        return full.EndsWith(Path.DirectorySeparatorChar)
            ? full
            : full + Path.DirectorySeparatorChar;
    }
}
