namespace Compuse.AgentLoop;

public sealed record McpServerConfig
{
    public const int DefaultMaxMessageBytes = 4 * 1024 * 1024;
    public const int DefaultMaxDiagnosticBytes = 16 * 1024;
    public static readonly TimeSpan DefaultCallTimeout = TimeSpan.FromSeconds(30);

    public McpServerConfig(
        string serverName,
        string executablePath,
        IReadOnlyList<string>? arguments = null,
        string? workingDirectory = null,
        IReadOnlyDictionary<string, string>? environmentVariables = null,
        TimeSpan? callTimeout = null,
        int maxMessageBytes = DefaultMaxMessageBytes,
        int maxDiagnosticBytes = DefaultMaxDiagnosticBytes)
    {
        if (string.IsNullOrWhiteSpace(serverName))
        {
            throw new ArgumentException("Server name is required.", nameof(serverName));
        }

        if (string.IsNullOrWhiteSpace(executablePath))
        {
            throw new ArgumentException("Executable path is required.", nameof(executablePath));
        }

        TimeSpan resolvedTimeout = callTimeout ?? DefaultCallTimeout;
        if (resolvedTimeout <= TimeSpan.Zero)
        {
            throw new ArgumentOutOfRangeException(nameof(callTimeout), resolvedTimeout, "Call timeout must be positive.");
        }

        if (maxMessageBytes <= 0)
        {
            throw new ArgumentOutOfRangeException(nameof(maxMessageBytes), maxMessageBytes, "MaxMessageBytes must be positive.");
        }

        if (maxDiagnosticBytes <= 0)
        {
            throw new ArgumentOutOfRangeException(nameof(maxDiagnosticBytes), maxDiagnosticBytes, "MaxDiagnosticBytes must be positive.");
        }

        ServerName = serverName.Trim();
        ExecutablePath = executablePath.Trim();
        Arguments = arguments is null ? [] : arguments.ToArray();
        WorkingDirectory = string.IsNullOrWhiteSpace(workingDirectory) ? null : workingDirectory.Trim();
        EnvironmentVariables = environmentVariables is null
            ? new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase)
            : new Dictionary<string, string>(environmentVariables, StringComparer.OrdinalIgnoreCase);
        CallTimeout = resolvedTimeout;
        MaxMessageBytes = maxMessageBytes;
        MaxDiagnosticBytes = maxDiagnosticBytes;
    }

    public string ServerName { get; }

    public string ExecutablePath { get; }

    public IReadOnlyList<string> Arguments { get; }

    public string? WorkingDirectory { get; }

    public IReadOnlyDictionary<string, string> EnvironmentVariables { get; }

    public TimeSpan CallTimeout { get; }

    public int MaxMessageBytes { get; }

    public int MaxDiagnosticBytes { get; }
}

public sealed class McpServerRegistry
{
    private readonly Dictionary<string, McpServerConfig> _servers;

    public McpServerRegistry(IEnumerable<McpServerConfig> servers)
    {
        ArgumentNullException.ThrowIfNull(servers);
        _servers = new Dictionary<string, McpServerConfig>(StringComparer.OrdinalIgnoreCase);
        foreach (McpServerConfig config in servers)
        {
            ArgumentNullException.ThrowIfNull(config);
            if (!_servers.TryAdd(config.ServerName, config))
            {
                throw new ArgumentException($"Duplicate MCP server registration for '{config.ServerName}'.", nameof(servers));
            }
        }
    }

    public IReadOnlyCollection<string> ServerNames => _servers.Keys;

    public bool TryGet(string serverName, out McpServerConfig? config)
    {
        if (string.IsNullOrWhiteSpace(serverName))
        {
            config = null;
            return false;
        }

        return _servers.TryGetValue(serverName.Trim(), out config);
    }
}
