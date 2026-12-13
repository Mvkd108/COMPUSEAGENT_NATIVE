using System.Text;
using Compuse.ApplicationSurface;
using Compuse.Contracts;
using Compuse.Discovery;
using Compuse.DropFiles;
using Compuse.Filesystem;
using Compuse.Protocol;
using Compuse.Requests;
using Compuse.Routing;
using Compuse.Runtime;
using Google.Protobuf;

namespace Compuse.Cli;

public static class CliApplication
{
    private const int MaxProtoPayloadBytes = 4 * 1024 * 1024;
    private const int ProtoReadBufferBytes = 81920;

    public const int ExitOk = 0;
    public const int ExitInvalid = 1;
    public const int ExitRefused = 2;
    public const int ExitFailed = 3;
    public const int ExitIndeterminate = 4;

    public static async Task<int> RunAsync(
        IReadOnlyList<string> args,
        Stream stdin,
        Stream stdout,
        TextWriter stderr,
        CancellationToken cancellationToken)
    {
        ArgumentNullException.ThrowIfNull(args);
        ArgumentNullException.ThrowIfNull(stdin);
        ArgumentNullException.ThrowIfNull(stdout);
        ArgumentNullException.ThrowIfNull(stderr);

        if (args.Count > 0 && string.Equals(args[0], "verify-after-action", StringComparison.OrdinalIgnoreCase))
        {
            return await VerifyAfterActionCli.RunAsync(args, stdout, stderr, cancellationToken).ConfigureAwait(false);
        }

        if (args.Count > 0 && string.Equals(args[0], "switchboard", StringComparison.OrdinalIgnoreCase))
        {
            return await SwitchboardCli.RunAsync(args, stdout, stderr, cancellationToken).ConfigureAwait(false);
        }

        if (args.Count > 0 && string.Equals(args[0], "hook", StringComparison.OrdinalIgnoreCase))
        {
            return CompanionCli.RunHook(args, stdout, stderr);
        }

        if (args.Count > 0 && string.Equals(args[0], "resume", StringComparison.OrdinalIgnoreCase))
        {
            return CompanionCli.RunResume(args, stdout, stderr);
        }

        if (args.Count > 0 && string.Equals(args[0], "recall", StringComparison.OrdinalIgnoreCase))
        {
            return CompanionCli.RunRecall(args, stdout, stderr);
        }

        if (args.Count > 0 && string.Equals(args[0], "commitments", StringComparison.OrdinalIgnoreCase))
        {
            return CompanionCli.RunCommitments(args, stdout, stderr);
        }

        if (args.Count > 0 && string.Equals(args[0], "digest", StringComparison.OrdinalIgnoreCase))
        {
            return CompanionCli.RunDigest(args, stdout, stderr);
        }

        if (args.Count > 0 && string.Equals(args[0], "warnings", StringComparison.OrdinalIgnoreCase))
        {
            return CompanionCli.RunWarnings(args, stdout, stderr);
        }

        if (args.Count > 0 && string.Equals(args[0], "discover-routines", StringComparison.OrdinalIgnoreCase))
        {
            return CompanionCli.RunDiscoverRoutines(args, stdout, stderr);
        }

        if (args.Count > 0 && string.Equals(args[0], "launch", StringComparison.OrdinalIgnoreCase))
        {
            return await WindowsTrayCompanion.RunAsync(args, stdout, stderr, cancellationToken).ConfigureAwait(false);
        }

        if (args.Count > 0 && string.Equals(args[0], "config", StringComparison.OrdinalIgnoreCase))
        {
            return CompuseConfig.RunCli(args, stdout, stderr);
        }

        if (args.Count > 0 && string.Equals(args[0], "integrate", StringComparison.OrdinalIgnoreCase))
        {
            return HookIntegrator.RunCli(args, stdout, stderr);
        }

        if (args.Count > 0 && string.Equals(args[0], "mcp", StringComparison.OrdinalIgnoreCase))
        {
            return await CompuseMcpServer.RunAsync(args, stdin, stdout, stderr, cancellationToken).ConfigureAwait(false);
        }

        if (args.Count > 0 && string.Equals(args[0], "run-goal", StringComparison.OrdinalIgnoreCase))
        {
            return await GoalRunnerCli.RunAsync(args, stdout, stderr, cancellationToken).ConfigureAwait(false);
        }

        byte[]? protoPayload = null;
        bool mayNeedProto = false;
        for (int index = 0; index < args.Count; index++)
        {
            if (args[index] == "--proto")
            {
                mayNeedProto = true;
                break;
            }
        }

        if (mayNeedProto)
        {
            try
            {
                protoPayload = await ReadProtoPayloadAsync(stdin, cancellationToken).ConfigureAwait(false);
            }
            catch (InvalidDataException ex)
            {
                stderr.WriteLine(ex.Message);
                stderr.Write(HelpText());
                return ExitInvalid;
            }
        }

        ParsedCommand parsed = CommandParser.Parse(args, protoPayload);
        if (parsed.ShowHelp)
        {
            stderr.Write(HelpText());
            return ExitOk;
        }

        if (parsed.Error is not null)
        {
            stderr.WriteLine(parsed.Error);
            stderr.Write(HelpText());
            return ExitInvalid;
        }

        DropFilesRequest request = parsed.Request!;
        WindowsFilesystemDiscovery discovery = new();
        DropFilesHandler handler = new(
            discovery,
            new FilesystemTransferBackend(discovery),
            new WindowsWindowDiscovery(),
            new ApplicationRecipeCatalog(new NotepadImportRecipe()));
        if (parsed.PlanOnly)
        {
            RouteDecision decision = handler.Plan(request, cancellationToken);
            WritePlan(stdout, stderr, decision);
            return decision.IsPlan ? ExitOk : ExitRefused;
        }

        await using OperationRuntime runtime = new(new SystemOperationClock());
        runtime.Register(handler);
        DateTimeOffset? deadline = parsed.DeadlineUtc ?? request.DeadlineUtc;
        OperationResult result = await runtime.RunAsync(
            request,
            request.CorrelationId,
            deadline,
            cancellationToken);
        WriteResult(stdout, stderr, result, parsed.Proto);
        return result.Outcome switch
        {
            OperationOutcome.Committed => ExitOk,
            OperationOutcome.Refused => ExitRefused,
            OperationOutcome.Failed => ExitFailed,
            OperationOutcome.Indeterminate => ExitIndeterminate,
            _ => ExitFailed
        };
    }

    public static string HelpText() =>
        """
        Usage:
          compuse drop-files --copy|--move --to <dir> [--plan] [--timeout <seconds>] [--correlation <guid>] <file>...
          compuse drop-files --copy|--move --app <process-image-name> [--window-class <class>] [--window-title <title>] [--pid <pid>] [--hwnd <hwnd>] [--plan] [--timeout <seconds>] [--correlation <guid>] <file>...
          compuse drop-files --proto [--plan] [--timeout <seconds>]
          compuse verify-after-action --pid <pid> --window <hwnd> --action <kind> --postcondition <kind> [options]
          compuse switchboard --enable [--pause] [--allow <process>]... [--exclude <process>]... [--timeline <path>] [--hooks <path>]
          compuse hook --file <path> --session <id> --source <name> --state <state> [options]
          compuse resume --timeline <path> --query <project> [--max <n>]
          compuse recall --timeline <path> [--query <text>] [--process <name>] [--max <n>]
          compuse commitments --store <path> [--scan-timeline <path>] [--all]
          compuse digest --timeline <path> --commitments <path> [--hours <n>]
          compuse warnings --timeline <path> [--min-repeats <n>]
          compuse discover-routines --dataset <jsonl-path> [--min-occurrences <n>]
          compuse launch --enable [--pause] [--data-dir <dir>] [--pipe <name>] [--allow <process>]... [--exclude <process>]...
          compuse config <init|show|verify-driver> [--file <path>]
          compuse integrate <claude-code|pwsh|codex> [--settings <path>] [--hooks-file <path>]
          compuse mcp [--data-dir <dir>]
          compuse run-goal --goal <text> [--config <path>] [--endpoint <url>] [--model <name>] [--interactive-approval] [--dataset <jsonl>]

        Source and destination paths may be relative; they are resolved against the current directory.
        --app imports the source file into a matching window of the named application using UI Automation.
        verify-after-action executes one Windows action, then reads back the application-owned state and
        returns committed only when the requested state is proven by an independent observation.
        Outcomes are written to stdout as key=value lines, including evidence after execute.
        Diagnostics are written to stderr.
        """ + Environment.NewLine;

    private static void WritePlan(Stream stdout, TextWriter stderr, RouteDecision decision)
    {
        StreamWriter writer = new(stdout, new UTF8Encoding(encoderShouldEmitUTF8Identifier: false), leaveOpen: true);
        if (decision.Plan is ExecutionPlan plan)
        {
            writer.WriteLine("outcome=plan");
            writer.WriteLine($"backend={plan.BackendId}");
            writer.WriteLine($"effect={plan.Effect.ToString().ToLowerInvariant()}");
            writer.WriteLine($"verification={plan.VerificationStrategy}");
            writer.WriteLine($"destination={plan.DestinationIdentity.NormalizedPath}");
            for (int index = 0; index < plan.Items.Count; index++)
            {
                PlannedItem item = plan.Items[index];
                writer.WriteLine($"source={item.SourcePath}");
                writer.WriteLine($"destination_file={item.DestinationPath}");
            }
        }
        else if (decision.ApplicationPlan is ApplicationImportPlan applicationPlan)
        {
            writer.WriteLine("outcome=plan");
            writer.WriteLine($"backend={applicationPlan.BackendId}");
            writer.WriteLine($"effect={applicationPlan.Effect.ToString().ToLowerInvariant()}");
            writer.WriteLine($"verification={applicationPlan.VerificationStrategy}");
            writer.WriteLine($"window={applicationPlan.Target.ProcessId}:{applicationPlan.Target.WindowTitle}");
            writer.WriteLine($"source={applicationPlan.SourcePath}");
        }
        else
        {
            writer.WriteLine("outcome=refused");
            writer.WriteLine($"code={decision.Refusal!.Code}");
            writer.WriteLine($"message={decision.Refusal.Message}");
            stderr.WriteLine(decision.Refusal.Message);
        }

        writer.Flush();
    }

    private static void WriteResult(Stream stdout, TextWriter stderr, OperationResult result, bool proto)
    {
        if (proto)
        {
            byte[] payload = OperationResultProtoMapper.ToProto(result).ToByteArray();
            stdout.Write(payload);
            stdout.Flush();
            return;
        }

        StreamWriter writer = new(stdout, new UTF8Encoding(encoderShouldEmitUTF8Identifier: false), leaveOpen: true);
        writer.WriteLine($"outcome={result.Outcome.ToString().ToLowerInvariant()}");
        writer.WriteLine($"correlation={result.CorrelationId}");
        if (result.Refusal is not null)
        {
            writer.WriteLine($"code={result.Refusal.Code}");
            stderr.WriteLine(result.Refusal.Message);
        }
        else if (result.Failure is not null)
        {
            writer.WriteLine($"code={result.Failure.Code}");
            stderr.WriteLine(result.Failure.Message);
        }

        for (int index = 0; index < result.Evidence.Count; index++)
        {
            VerificationEvidence item = result.Evidence[index];
            writer.WriteLine($"evidence={KindToken(item.Kind)}:{item.Code}");
            if (item.ArtifactReference is not null)
            {
                writer.WriteLine($"artifact={item.ArtifactReference}");
            }
        }

        writer.Flush();
    }

    private static string KindToken(VerificationEvidenceKind kind) =>
        kind switch
        {
            VerificationEvidenceKind.OsApiReturn => "os_api_return",
            VerificationEvidenceKind.ExternalSideEffectObservation => "external_side_effect_observation",
            VerificationEvidenceKind.DiagnosticArtifact => "diagnostic_artifact",
            _ => "unknown"
        };

    private static async Task<byte[]> ReadProtoPayloadAsync(
        Stream stdin,
        CancellationToken cancellationToken)
    {
        using MemoryStream buffer = new();
        byte[] chunk = new byte[ProtoReadBufferBytes];
        while (true)
        {
            int read = await stdin.ReadAsync(chunk, cancellationToken).ConfigureAwait(false);
            if (read == 0)
            {
                break;
            }

            if (buffer.Length > MaxProtoPayloadBytes - read)
            {
                throw new InvalidDataException(
                    $"Protobuf input exceeds the maximum size of {MaxProtoPayloadBytes} bytes.");
            }

            await buffer.WriteAsync(chunk.AsMemory(0, read), cancellationToken).ConfigureAwait(false);
        }

        return buffer.ToArray();
    }
}
