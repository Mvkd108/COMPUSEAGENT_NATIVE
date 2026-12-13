using System.Globalization;
using System.Text;
using Compuse.AgentLoop;
using Compuse.Contracts;
using Compuse.Observer;
using Compuse.Runtime;

namespace Compuse.Cli;

internal static class GoalRunnerCli
{
    internal static async Task<int> RunAsync(
        IReadOnlyList<string> args,
        Stream stdout,
        TextWriter stderr,
        CancellationToken cancellationToken)
    {
        string? goal = null;
        string configPath = CompuseConfig.DefaultConfigPath();
        string? datasetPath = null;
        string? endpointOverride = null;
        string? modelOverride = null;
        int maxSteps = 12;
        bool interactiveApproval = false;
        List<string> allowedServers = [];
        List<string> allowedPaths = [];

        for (int index = 1; index < args.Count; index++)
        {
            string token = args[index];
            switch (token)
            {
                case "-h":
                case "--help":
                    stderr.WriteLine("Usage: compuse run-goal --goal <text> [--config <path>] [--endpoint <url>] [--model <name>] [--max-steps <n>] [--allow-server <name>]... [--allow-path <dir>]... [--interactive-approval] [--dataset <jsonl>]");
                    return CliApplication.ExitOk;
                case "--goal":
                    if (!TryNext(args, ref index, out goal, stderr, "--goal"))
                    {
                        return CliApplication.ExitInvalid;
                    }

                    break;
                case "--config":
                    if (!TryNext(args, ref index, out string? cfg, stderr, "--config"))
                    {
                        return CliApplication.ExitInvalid;
                    }

                    configPath = cfg!;
                    break;
                case "--endpoint":
                    if (!TryNext(args, ref index, out endpointOverride, stderr, "--endpoint"))
                    {
                        return CliApplication.ExitInvalid;
                    }

                    break;
                case "--model":
                    if (!TryNext(args, ref index, out modelOverride, stderr, "--model"))
                    {
                        return CliApplication.ExitInvalid;
                    }

                    break;
                case "--dataset":
                    if (!TryNext(args, ref index, out datasetPath, stderr, "--dataset"))
                    {
                        return CliApplication.ExitInvalid;
                    }

                    break;
                case "--allow-server":
                    if (!TryNext(args, ref index, out string? srv, stderr, "--allow-server"))
                    {
                        return CliApplication.ExitInvalid;
                    }

                    allowedServers.Add(srv!);
                    break;
                case "--allow-path":
                    if (!TryNext(args, ref index, out string? path, stderr, "--allow-path"))
                    {
                        return CliApplication.ExitInvalid;
                    }

                    allowedPaths.Add(path!);
                    break;
                case "--max-steps":
                    if (!TryNext(args, ref index, out string? stepsText, stderr, "--max-steps")
                        || !int.TryParse(stepsText, NumberStyles.Integer, CultureInfo.InvariantCulture, out maxSteps)
                        || maxSteps <= 0
                        || maxSteps > AgentTaskRequest.MaxAllowedSteps)
                    {
                        stderr.WriteLine($"--max-steps must be between 1 and {AgentTaskRequest.MaxAllowedSteps}.");
                        return CliApplication.ExitInvalid;
                    }

                    break;
                case "--interactive-approval":
                    interactiveApproval = true;
                    break;
                default:
                    stderr.WriteLine($"Unknown run-goal option: {token}");
                    return CliApplication.ExitInvalid;
            }
        }

        if (string.IsNullOrWhiteSpace(goal))
        {
            stderr.WriteLine("--goal is required.");
            return CliApplication.ExitInvalid;
        }

        CompuseConfig config = CompuseConfig.LoadOrDefault(configPath);
        string? endpointText = endpointOverride ?? config.Planner?.Endpoint;
        string? model = modelOverride ?? config.Planner?.Model;

        if (string.IsNullOrWhiteSpace(endpointText) || !Uri.TryCreate(endpointText, UriKind.Absolute, out Uri? endpointUri))
        {
            stderr.WriteLine("A valid planner endpoint URL is required (--endpoint or config.json planner.endpoint).");
            return CliApplication.ExitInvalid;
        }

        if (string.IsNullOrWhiteSpace(model))
        {
            stderr.WriteLine("A planner model name is required (--model or config.json planner.model).");
            return CliApplication.ExitInvalid;
        }

        string? apiKey = string.IsNullOrWhiteSpace(config.Planner?.ApiKeyEnvVar)
            ? null
            : Environment.GetEnvironmentVariable(config.Planner.ApiKeyEnvVar);

        McpServerRegistry registry = config.BuildMcpRegistry();
        IReadOnlyList<string>? effectiveAllowedServers = allowedServers.Count > 0
            ? allowedServers
            : (registry.ServerNames.Count > 0 ? registry.ServerNames.ToArray() : null);

        TaskCapabilityScope? scope = (effectiveAllowedServers is not null || allowedPaths.Count > 0)
            ? new TaskCapabilityScope(
                allowedMcpServers: effectiveAllowedServers,
                allowedPathPrefixes: allowedPaths.Count > 0 ? allowedPaths : null)
            : null;

        IExternalActionGate gate = interactiveApproval
            ? Win32ExternalActionGate.Instance
            : DenyAllExternalActionGate.Instance;

        await using StdioMcpToolClient mcpClient = new(registry);
        using OpenAiCompatibleAgentPlanner planner = new(
            new OpenAiPlannerOptions(endpointUri, model, apiKey, effectiveAllowedServers));
        await using OperationRuntime runtime = new(new SystemOperationClock());

        AgentTaskRunner runner = new(
            runtime,
            externalActionGate: gate,
            mcpToolClient: mcpClient,
            capabilityScope: scope);

        AgentTaskReport report = await runner.ExecutePlannedAsync(
            CorrelationId.New(),
            goal,
            planner,
            maxSteps: maxSteps,
            cancellationToken: cancellationToken).ConfigureAwait(false);

        if (!string.IsNullOrWhiteSpace(datasetPath) && report.Trace.Count > 0)
        {
            _ = TraceDatasetExporter.AppendJsonl(
                datasetPath,
                goal,
                report,
                redactText: static text => TextRedactor.Redact(text).RedactedText);
        }

        using StreamWriter writer = new(stdout, new UTF8Encoding(encoderShouldEmitUTF8Identifier: false), leaveOpen: true);
        writer.WriteLine($"outcome={report.Result.Outcome.ToString().ToLowerInvariant()}");
        writer.WriteLine($"correlation={report.Result.CorrelationId}");
        writer.WriteLine($"steps={report.Trace.Count.ToString(CultureInfo.InvariantCulture)}");
        if (report.Result.Refusal is not null)
        {
            writer.WriteLine($"code={report.Result.Refusal.Code}");
            stderr.WriteLine(report.Result.Refusal.Message);
        }
        else if (report.Result.Failure is not null)
        {
            writer.WriteLine($"code={report.Result.Failure.Code}");
            stderr.WriteLine(report.Result.Failure.Message);
        }

        foreach (VerifiedTraceEntry entry in report.Trace)
        {
            writer.WriteLine($"step={entry.StepIndex.ToString(CultureInfo.InvariantCulture)} outcome={entry.Outcome} risk={entry.Risk} code={entry.ObservedEffectCode ?? "none"} summary={entry.ActionSummary}");
        }

        writer.Flush();

        return report.Result.Outcome switch
        {
            OperationOutcome.Committed => CliApplication.ExitOk,
            OperationOutcome.Refused => CliApplication.ExitRefused,
            OperationOutcome.Failed => CliApplication.ExitFailed,
            OperationOutcome.Indeterminate => CliApplication.ExitIndeterminate,
            _ => CliApplication.ExitFailed
        };
    }

    private static bool TryNext(
        IReadOnlyList<string> args,
        ref int index,
        out string? value,
        TextWriter stderr,
        string optionName)
    {
        if (index + 1 >= args.Count)
        {
            stderr.WriteLine($"{optionName} requires a value.");
            value = null;
            return false;
        }

        value = args[++index];
        return true;
    }
}
