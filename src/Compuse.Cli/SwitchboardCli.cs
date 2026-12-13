using System.Globalization;
using System.Text;
using Compuse.Observer;

namespace Compuse.Cli;

internal static class SwitchboardCli
{
    internal static async Task<int> RunAsync(
        IReadOnlyList<string> args,
        Stream stdout,
        TextWriter stderr,
        CancellationToken cancellationToken)
    {
        bool showHelp = false;
        bool enable = false;
        bool paused = false;
        string? timelinePath = null;
        string? hooksPath = null;
        List<string> allow = [];
        List<string> exclude = [];

        for (int index = 1; index < args.Count; index++)
        {
            string token = args[index];
            switch (token)
            {
                case "-h":
                case "--help":
                    showHelp = true;
                    break;
                case "--enable":
                    enable = true;
                    break;
                case "--pause":
                    paused = true;
                    break;
                case "--allow":
                    if (index + 1 >= args.Count)
                    {
                        stderr.WriteLine("--allow requires a process name.");
                        return CliApplication.ExitInvalid;
                    }

                    allow.Add(args[++index]);
                    break;
                case "--exclude":
                    if (index + 1 >= args.Count)
                    {
                        stderr.WriteLine("--exclude requires a process name.");
                        return CliApplication.ExitInvalid;
                    }

                    exclude.Add(args[++index]);
                    break;
                case "--timeline":
                    if (index + 1 >= args.Count)
                    {
                        stderr.WriteLine("--timeline requires a file path.");
                        return CliApplication.ExitInvalid;
                    }

                    timelinePath = args[++index];
                    break;
                case "--hooks":
                    if (index + 1 >= args.Count)
                    {
                        stderr.WriteLine("--hooks requires a file path.");
                        return CliApplication.ExitInvalid;
                    }

                    hooksPath = args[++index];
                    break;
                default:
                    stderr.WriteLine($"Unknown switchboard option: {token}");
                    stderr.Write(HelpText());
                    return CliApplication.ExitInvalid;
            }
        }

        if (showHelp)
        {
            stderr.Write(HelpText());
            return CliApplication.ExitOk;
        }

        if (!enable)
        {
            stderr.WriteLine("Observation is off by default. Pass --enable to inspect allowed developer/agent windows.");
            return CliApplication.ExitRefused;
        }

        ObserverPolicy basePolicy = ObserverPolicy.DefaultDeveloperSwitchboard(isEnabled: true, isPaused: paused);
        ObserverPolicy policy = new(
            isEnabled: true,
            isPaused: paused,
            allowedProcessNames: allow.Count > 0 ? allow : basePolicy.AllowedProcessNames,
            excludedProcessNames: exclude);

        ITimelineStore? store = string.IsNullOrWhiteSpace(timelinePath)
            ? null
            : new DpapiTimelineStore(timelinePath);
        IAgentHookStore? hookStore = string.IsNullOrWhiteSpace(hooksPath)
            ? null
            : new DpapiAgentHookStore(hooksPath);

        SessionSwitchboard switchboard = new(WindowsAccessibilityWindowTextSource.Instance, store, hookStore);
        IReadOnlyList<SessionQueueItem> queue = await switchboard.PollQueueAsync(policy, cancellationToken).ConfigureAwait(false);

        using StreamWriter writer = new(stdout, new UTF8Encoding(encoderShouldEmitUTF8Identifier: false), leaveOpen: true);
        writer.WriteLine($"observer_status={(paused ? "paused" : "active")}");
        writer.WriteLine($"sessions={queue.Count.ToString(CultureInfo.InvariantCulture)}");
        foreach (SessionQueueItem item in queue)
        {
            writer.WriteLine(
                $"priority={item.Priority.ToString(CultureInfo.InvariantCulture)} state={item.State} pid={item.Pid.ToString(CultureInfo.InvariantCulture)} process={item.ProcessName} title={item.WindowTitle} reason={item.Reason}");
        }

        writer.Flush();
        return CliApplication.ExitOk;
    }

    private static string HelpText()
    {
        return string.Join(
            "\n",
            "Usage: compuse switchboard --enable [--pause] [--allow <process>]... [--exclude <process>]... [--timeline <path>] [--hooks <path>]",
            "  Inspects allowed developer/agent windows via accessibility text (never screenshots),",
            "  redacts secrets/passwords, and prints a prioritized attention queue.",
            "");
    }
}
