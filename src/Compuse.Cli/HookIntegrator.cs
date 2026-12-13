using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace Compuse.Cli;

internal static class HookIntegrator
{
    internal static int RunCli(IReadOnlyList<string> args, Stream stdout, TextWriter stderr)
    {
        if (args.Count < 2 || args[1] is "-h" or "--help")
        {
            stderr.WriteLine("Usage: compuse integrate <claude-code|pwsh|codex> [--settings <path>] [--hooks-file <path>] [--exe <path>]");
            return CliApplication.ExitOk;
        }

        string target = args[1].Trim().ToLowerInvariant();
        string? settingsPath = null;
        string hooksFile = Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
            "Compuse",
            "hooks.dpapi");
        string exePath = Environment.ProcessPath ?? "compuse.exe";

        for (int index = 2; index < args.Count; index++)
        {
            string token = args[index];
            switch (token)
            {
                case "--settings":
                    if (index + 1 >= args.Count)
                    {
                        stderr.WriteLine("--settings requires a path.");
                        return CliApplication.ExitInvalid;
                    }

                    settingsPath = args[++index];
                    break;
                case "--hooks-file":
                    if (index + 1 >= args.Count)
                    {
                        stderr.WriteLine("--hooks-file requires a path.");
                        return CliApplication.ExitInvalid;
                    }

                    hooksFile = args[++index];
                    break;
                case "--exe":
                    if (index + 1 >= args.Count)
                    {
                        stderr.WriteLine("--exe requires a path.");
                        return CliApplication.ExitInvalid;
                    }

                    exePath = args[++index];
                    break;
                default:
                    stderr.WriteLine($"Unknown integrate option: {token}");
                    return CliApplication.ExitInvalid;
            }
        }

        using StreamWriter writer = new(stdout, new UTF8Encoding(encoderShouldEmitUTF8Identifier: false), leaveOpen: true);

        switch (target)
        {
            case "claude-code":
                string claudeSettings = settingsPath ?? Path.Combine(
                    Environment.GetFolderPath(Environment.SpecialFolder.UserProfile),
                    ".claude",
                    "settings.json");
                InstallClaudeCodeHooks(claudeSettings, exePath, hooksFile);
                writer.WriteLine("outcome=integrated");
                writer.WriteLine("target=claude-code");
                writer.WriteLine($"settings={Path.GetFullPath(claudeSettings)}");
                writer.Flush();
                return CliApplication.ExitOk;
            case "pwsh":
                string pwshSnippet = BuildPowerShellHookSnippet(exePath, hooksFile);
                if (!string.IsNullOrWhiteSpace(settingsPath))
                {
                    AppendSnippetIfMissing(settingsPath, pwshSnippet, "# Compuse Switchboard Hook");
                    writer.WriteLine("outcome=integrated");
                    writer.WriteLine("target=pwsh");
                    writer.WriteLine($"settings={Path.GetFullPath(settingsPath)}");
                }
                else
                {
                    writer.WriteLine(pwshSnippet);
                }

                writer.Flush();
                return CliApplication.ExitOk;
            case "codex":
                string codexCmd = $"\"{exePath}\" hook --file \"{Path.GetFullPath(hooksFile)}\" --source codex --session \"$env:CODEX_SESSION_ID\" --state waiting_for_input --title \"Codex\" --reason \"Needs input\"";
                writer.WriteLine("outcome=ready");
                writer.WriteLine("target=codex");
                writer.WriteLine($"command={codexCmd}");
                writer.Flush();
                return CliApplication.ExitOk;
            default:
                stderr.WriteLine($"Unknown integration target: {target}");
                return CliApplication.ExitInvalid;
        }
    }

    internal static void InstallClaudeCodeHooks(string settingsPath, string exePath, string hooksFile)
    {
        string fullSettings = Path.GetFullPath(settingsPath);
        string? directory = Path.GetDirectoryName(fullSettings);
        if (!string.IsNullOrEmpty(directory))
        {
            _ = Directory.CreateDirectory(directory);
        }

        JsonObject root = File.Exists(fullSettings)
            ? (JsonNode.Parse(File.ReadAllText(fullSettings, Encoding.UTF8)) as JsonObject ?? new JsonObject())
            : new JsonObject();

        JsonObject hooks = root["hooks"] as JsonObject ?? new JsonObject();
        root["hooks"] = hooks;

        string fullHooksFile = Path.GetFullPath(hooksFile);
        AddHookEntry(
            hooks,
            "Notification",
            $"\"{exePath}\" hook --file \"{fullHooksFile}\" --source claude-code --session claude --state waiting_for_approval --title \"Claude Code\" --reason \"Needs approval\"");
        AddHookEntry(
            hooks,
            "Stop",
            $"\"{exePath}\" hook --file \"{fullHooksFile}\" --source claude-code --session claude --state finished --title \"Claude Code\" --reason \"Turn completed\"");

        string serialized = root.ToJsonString(new JsonSerializerOptions { WriteIndented = true });
        File.WriteAllText(fullSettings, serialized + "\n", new UTF8Encoding(encoderShouldEmitUTF8Identifier: false));
    }

    private static void AddHookEntry(JsonObject hooks, string eventName, string command)
    {
        JsonArray list = hooks[eventName] as JsonArray ?? [];
        hooks[eventName] = list;

        foreach (JsonNode? existing in list)
        {
            if (existing?.ToJsonString().Contains("compuse", StringComparison.OrdinalIgnoreCase) == true)
            {
                return;
            }
        }

        JsonObject entry = new()
        {
            ["matcher"] = "*",
            ["hooks"] = new JsonArray
            {
                new JsonObject
                {
                    ["type"] = "command",
                    ["command"] = command
                }
            }
        };
        list.Add(entry);
    }

    private static string BuildPowerShellHookSnippet(string exePath, string hooksFile)
    {
        string fullHooks = Path.GetFullPath(hooksFile);
        return string.Join(
            "\n",
            "# Compuse Switchboard Hook",
            "function Invoke-CompusePromptHook {",
            "    $code = $LASTEXITCODE",
            "    $state = if ($code -and $code -ne 0) { 'failed' } else { 'finished' }",
            $"    & '{exePath}' hook --file '{fullHooks}' --source pwsh --session \"pwsh-$PID\" --pid $PID --state $state --title (Split-Path -Leaf (Get-Location)) --reason \"Exit code $code\" 2>$null | Out-Null",
            "}");
    }

    private static void AppendSnippetIfMissing(string profilePath, string snippet, string marker)
    {
        string full = Path.GetFullPath(profilePath);
        string? dir = Path.GetDirectoryName(full);
        if (!string.IsNullOrEmpty(dir))
        {
            _ = Directory.CreateDirectory(dir);
        }

        string existing = File.Exists(full) ? File.ReadAllText(full, Encoding.UTF8) : string.Empty;
        if (!existing.Contains(marker, StringComparison.Ordinal))
        {
            File.AppendAllText(full, "\n" + snippet + "\n", new UTF8Encoding(encoderShouldEmitUTF8Identifier: false));
        }
    }
}
