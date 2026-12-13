using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using Compuse.AgentLoop;

namespace Compuse.Cli;

internal sealed record CompusePlannerConfig(
    string? Endpoint = null,
    string? Model = null,
    string? ApiKeyEnvVar = null);

internal sealed record CompuseMcpServerEntry(
    string ServerName,
    string ExecutablePath,
    IReadOnlyList<string>? Arguments = null);

internal sealed record CompuseConfig(
    string? CuaDriverPath = null,
    string? CuaDriverSha256 = null,
    int RetentionDays = 30,
    IReadOnlyList<string>? AllowedProcesses = null,
    IReadOnlyList<string>? ExcludedProcesses = null,
    CompusePlannerConfig? Planner = null,
    IReadOnlyList<CompuseMcpServerEntry>? McpServers = null)
{
    private static readonly JsonSerializerOptions SerializerOptions = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
        WriteIndented = true
    };

    public static string DefaultConfigPath() =>
        Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
            "Compuse",
            "config.json");

    public static CompuseConfig CreateDefault() =>
        new(
            CuaDriverPath: Environment.GetEnvironmentVariable("COMPUSE_CUA_DRIVER_EXE"),
            CuaDriverSha256: null,
            RetentionDays: 30,
            AllowedProcesses: ["WindowsTerminal", "pwsh", "powershell", "cmd", "Code", "Cursor", "conhost"],
            ExcludedProcesses: [],
            Planner: new CompusePlannerConfig(
                Endpoint: "http://localhost:11434/v1/chat/completions",
                Model: "qwen2.5:7b",
                ApiKeyEnvVar: "COMPUSE_PLANNER_API_KEY"),
            McpServers: []);

    public static CompuseConfig LoadOrDefault(string path)
    {
        string full = Path.GetFullPath(path);
        if (!File.Exists(full))
        {
            return CreateDefault();
        }

        string json = File.ReadAllText(full, Encoding.UTF8);
        return JsonSerializer.Deserialize<CompuseConfig>(json, SerializerOptions) ?? CreateDefault();
    }

    public void Save(string path)
    {
        string full = Path.GetFullPath(path);
        string? dir = Path.GetDirectoryName(full);
        if (!string.IsNullOrEmpty(dir))
        {
            _ = Directory.CreateDirectory(dir);
        }

        string json = JsonSerializer.Serialize(this, SerializerOptions);
        File.WriteAllText(full, json, new UTF8Encoding(encoderShouldEmitUTF8Identifier: false));
    }

    public McpServerRegistry BuildMcpRegistry()
    {
        if (McpServers is null || McpServers.Count == 0)
        {
            return new McpServerRegistry([]);
        }

        return new McpServerRegistry(McpServers.Select(static entry =>
            new McpServerConfig(entry.ServerName, entry.ExecutablePath, entry.Arguments)));
    }

    public (bool Valid, string? ActualSha256, string Message) VerifyCuaDriver()
    {
        if (string.IsNullOrWhiteSpace(CuaDriverPath))
        {
            return (false, null, "cuaDriverPath is not configured.");
        }

        string fullPath = Path.GetFullPath(CuaDriverPath);
        if (!File.Exists(fullPath))
        {
            return (false, null, $"cua-driver binary not found at '{fullPath}'.");
        }

        using FileStream stream = File.OpenRead(fullPath);
        byte[] hash = SHA256.HashData(stream);
        string hex = Convert.ToHexString(hash).ToLowerInvariant();

        if (!string.IsNullOrWhiteSpace(CuaDriverSha256))
        {
            string expected = CuaDriverSha256.Trim().ToLowerInvariant();
            if (!string.Equals(hex, expected, StringComparison.Ordinal))
            {
                return (false, hex, $"SHA-256 mismatch for '{fullPath}': expected {expected}, got {hex}.");
            }
        }

        return (true, hex, $"Verified cua-driver binary at '{fullPath}'.");
    }

    internal static int RunCli(IReadOnlyList<string> args, Stream stdout, TextWriter stderr)
    {
        if (args.Count < 2 || args[1] is "-h" or "--help")
        {
            stderr.WriteLine("Usage: compuse config <init|show|verify-driver> [--file <path>]");
            return CliApplication.ExitOk;
        }

        string subcommand = args[1].Trim().ToLowerInvariant();
        string configPath = DefaultConfigPath();

        for (int index = 2; index < args.Count; index++)
        {
            if (args[index] == "--file" && index + 1 < args.Count)
            {
                configPath = args[++index];
            }
            else
            {
                stderr.WriteLine($"Unknown config option: {args[index]}");
                return CliApplication.ExitInvalid;
            }
        }

        using StreamWriter writer = new(stdout, new UTF8Encoding(encoderShouldEmitUTF8Identifier: false), leaveOpen: true);

        switch (subcommand)
        {
            case "init":
                CompuseConfig created = CreateDefault();
                created.Save(configPath);
                writer.WriteLine("outcome=initialized");
                writer.WriteLine($"file={Path.GetFullPath(configPath)}");
                writer.Flush();
                return CliApplication.ExitOk;
            case "show":
                CompuseConfig loaded = LoadOrDefault(configPath);
                writer.WriteLine(JsonSerializer.Serialize(loaded, SerializerOptions));
                writer.Flush();
                return CliApplication.ExitOk;
            case "verify-driver":
                CompuseConfig cfg = LoadOrDefault(configPath);
                (bool valid, string? sha, string message) = cfg.VerifyCuaDriver();
                writer.WriteLine($"valid={(valid ? "true" : "false")}");
                if (sha is not null)
                {
                    writer.WriteLine($"sha256={sha}");
                }

                writer.WriteLine($"message={message}");
                writer.Flush();
                return valid ? CliApplication.ExitOk : CliApplication.ExitRefused;
            default:
                stderr.WriteLine($"Unknown config subcommand: {subcommand}");
                return CliApplication.ExitInvalid;
        }
    }
}
