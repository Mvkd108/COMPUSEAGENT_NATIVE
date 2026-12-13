using System.Globalization;
using System.Text;
using Compuse.AgentLoop;
using Compuse.Observer;

namespace Compuse.Cli;

internal static class CompanionCli
{
    internal static int RunHook(
        IReadOnlyList<string> args,
        Stream stdout,
        TextWriter stderr)
    {
        string? filePath = null;
        string? sessionId = null;
        string? source = null;
        string? stateText = null;
        string? title = null;
        string? reason = null;
        string? workstream = null;
        uint pid = 0;

        for (int index = 1; index < args.Count; index++)
        {
            string token = args[index];
            switch (token)
            {
                case "-h":
                case "--help":
                    stderr.WriteLine("Usage: compuse hook --file <path> --session <id> --source <name> --state <idle|running|finished|failed|waiting_for_input|waiting_for_approval> [--pid <pid>] [--title <title>] [--reason <text>] [--workstream <name>]");
                    return CliApplication.ExitOk;
                case "--file":
                    if (!TryReadNext(args, ref index, out filePath, stderr, "--file"))
                    {
                        return CliApplication.ExitInvalid;
                    }

                    break;
                case "--session":
                    if (!TryReadNext(args, ref index, out sessionId, stderr, "--session"))
                    {
                        return CliApplication.ExitInvalid;
                    }

                    break;
                case "--source":
                    if (!TryReadNext(args, ref index, out source, stderr, "--source"))
                    {
                        return CliApplication.ExitInvalid;
                    }

                    break;
                case "--state":
                    if (!TryReadNext(args, ref index, out stateText, stderr, "--state"))
                    {
                        return CliApplication.ExitInvalid;
                    }

                    break;
                case "--title":
                    if (!TryReadNext(args, ref index, out title, stderr, "--title"))
                    {
                        return CliApplication.ExitInvalid;
                    }

                    break;
                case "--reason":
                    if (!TryReadNext(args, ref index, out reason, stderr, "--reason"))
                    {
                        return CliApplication.ExitInvalid;
                    }

                    break;
                case "--workstream":
                    if (!TryReadNext(args, ref index, out workstream, stderr, "--workstream"))
                    {
                        return CliApplication.ExitInvalid;
                    }

                    break;
                case "--pid":
                    if (!TryReadNext(args, ref index, out string? pidText, stderr, "--pid")
                        || !uint.TryParse(pidText, NumberStyles.Integer, CultureInfo.InvariantCulture, out pid))
                    {
                        stderr.WriteLine("--pid must be a non-negative integer.");
                        return CliApplication.ExitInvalid;
                    }

                    break;
                default:
                    stderr.WriteLine($"Unknown hook option: {token}");
                    return CliApplication.ExitInvalid;
            }
        }

        if (string.IsNullOrWhiteSpace(filePath)
            || string.IsNullOrWhiteSpace(sessionId)
            || string.IsNullOrWhiteSpace(source)
            || string.IsNullOrWhiteSpace(stateText))
        {
            stderr.WriteLine("--file, --session, --source, and --state are required.");
            return CliApplication.ExitInvalid;
        }

        if (!TryParseState(stateText, out SessionAttentionState state))
        {
            stderr.WriteLine($"Unknown attention state: {stateText}");
            return CliApplication.ExitInvalid;
        }

        DpapiAgentHookStore store = new(filePath);
        AgentHookEvent hookEvent = new(
            sessionId,
            source,
            pid,
            title ?? sessionId,
            state,
            reason ?? state.ToString(),
            workstream,
            DateTimeOffset.UtcNow);
        store.Record(hookEvent);

        using StreamWriter writer = CreateWriter(stdout);
        writer.WriteLine("outcome=recorded");
        writer.WriteLine($"session={hookEvent.SessionId}");
        writer.WriteLine($"state={hookEvent.State}");
        writer.Flush();
        return CliApplication.ExitOk;
    }

    internal static int RunResume(
        IReadOnlyList<string> args,
        Stream stdout,
        TextWriter stderr)
    {
        string? timelinePath = null;
        string? query = null;
        int maxEntries = 25;

        for (int index = 1; index < args.Count; index++)
        {
            string token = args[index];
            switch (token)
            {
                case "-h":
                case "--help":
                    stderr.WriteLine("Usage: compuse resume --timeline <path> --query <project> [--max <n>]");
                    return CliApplication.ExitOk;
                case "--timeline":
                    if (!TryReadNext(args, ref index, out timelinePath, stderr, "--timeline"))
                    {
                        return CliApplication.ExitInvalid;
                    }

                    break;
                case "--query":
                    if (!TryReadNext(args, ref index, out query, stderr, "--query"))
                    {
                        return CliApplication.ExitInvalid;
                    }

                    break;
                case "--max":
                    if (!TryReadNext(args, ref index, out string? maxText, stderr, "--max")
                        || !int.TryParse(maxText, NumberStyles.Integer, CultureInfo.InvariantCulture, out maxEntries)
                        || maxEntries <= 0)
                    {
                        stderr.WriteLine("--max must be a positive integer.");
                        return CliApplication.ExitInvalid;
                    }

                    break;
                default:
                    stderr.WriteLine($"Unknown resume option: {token}");
                    return CliApplication.ExitInvalid;
            }
        }

        if (string.IsNullOrWhiteSpace(timelinePath) || string.IsNullOrWhiteSpace(query))
        {
            stderr.WriteLine("--timeline and --query are required.");
            return CliApplication.ExitInvalid;
        }

        DpapiTimelineStore store = new(timelinePath);
        ContextResumeSnapshot snapshot = ContextResumer.BuildResume(store, query, maxEntries: maxEntries);

        using StreamWriter writer = CreateWriter(stdout);
        writer.WriteLine($"query={snapshot.Query}");
        writer.WriteLine($"matches={snapshot.MatchCount.ToString(CultureInfo.InvariantCulture)}");
        writer.WriteLine($"state={snapshot.LastAttentionState}");
        writer.WriteLine($"reason={snapshot.LastAttentionReason}");
        if (snapshot.LastProcessName is not null)
        {
            writer.WriteLine($"last_process={snapshot.LastProcessName}");
        }

        if (snapshot.LastWindowTitle is not null)
        {
            writer.WriteLine($"last_title={snapshot.LastWindowTitle}");
        }

        foreach (string title in snapshot.RecentWindowTitles)
        {
            writer.WriteLine($"window={title}");
        }

        writer.Flush();
        return CliApplication.ExitOk;
    }

    internal static int RunRecall(
        IReadOnlyList<string> args,
        Stream stdout,
        TextWriter stderr)
    {
        string? timelinePath = null;
        string? query = null;
        string? processName = null;
        int maxResults = 25;

        for (int index = 1; index < args.Count; index++)
        {
            string token = args[index];
            switch (token)
            {
                case "-h":
                case "--help":
                    stderr.WriteLine("Usage: compuse recall --timeline <path> [--query <text>] [--process <name>] [--max <n>]");
                    return CliApplication.ExitOk;
                case "--timeline":
                    if (!TryReadNext(args, ref index, out timelinePath, stderr, "--timeline"))
                    {
                        return CliApplication.ExitInvalid;
                    }

                    break;
                case "--query":
                    if (!TryReadNext(args, ref index, out query, stderr, "--query"))
                    {
                        return CliApplication.ExitInvalid;
                    }

                    break;
                case "--process":
                    if (!TryReadNext(args, ref index, out processName, stderr, "--process"))
                    {
                        return CliApplication.ExitInvalid;
                    }

                    break;
                case "--max":
                    if (!TryReadNext(args, ref index, out string? maxText, stderr, "--max")
                        || !int.TryParse(maxText, NumberStyles.Integer, CultureInfo.InvariantCulture, out maxResults)
                        || maxResults <= 0)
                    {
                        stderr.WriteLine("--max must be a positive integer.");
                        return CliApplication.ExitInvalid;
                    }

                    break;
                default:
                    stderr.WriteLine($"Unknown recall option: {token}");
                    return CliApplication.ExitInvalid;
            }
        }

        if (string.IsNullOrWhiteSpace(timelinePath))
        {
            stderr.WriteLine("--timeline is required.");
            return CliApplication.ExitInvalid;
        }

        DpapiTimelineStore store = new(timelinePath);
        IReadOnlyList<TimelineEntry> entries = store.Recall(query, processName, sinceUtc: null, maxResults: maxResults);

        using StreamWriter writer = CreateWriter(stdout);
        writer.WriteLine($"matches={entries.Count.ToString(CultureInfo.InvariantCulture)}");
        foreach (TimelineEntry entry in entries)
        {
            string singleLine = entry.RedactedText.Replace('\r', ' ').Replace('\n', ' ').Trim();
            writer.WriteLine(
                $"at={entry.ObservedAtUtc.ToString("O", CultureInfo.InvariantCulture)} process={entry.ProcessName} title={entry.WindowTitle} text={singleLine}");
        }

        writer.Flush();
        return CliApplication.ExitOk;
    }

    internal static int RunCommitments(
        IReadOnlyList<string> args,
        Stream stdout,
        TextWriter stderr)
    {
        string? storePath = null;
        string? scanTimelinePath = null;
        bool includeClosed = false;

        for (int index = 1; index < args.Count; index++)
        {
            string token = args[index];
            switch (token)
            {
                case "-h":
                case "--help":
                    stderr.WriteLine("Usage: compuse commitments --store <path> [--scan-timeline <path>] [--all]");
                    return CliApplication.ExitOk;
                case "--store":
                    if (!TryReadNext(args, ref index, out storePath, stderr, "--store"))
                    {
                        return CliApplication.ExitInvalid;
                    }

                    break;
                case "--scan-timeline":
                    if (!TryReadNext(args, ref index, out scanTimelinePath, stderr, "--scan-timeline"))
                    {
                        return CliApplication.ExitInvalid;
                    }

                    break;
                case "--all":
                    includeClosed = true;
                    break;
                default:
                    stderr.WriteLine($"Unknown commitments option: {token}");
                    return CliApplication.ExitInvalid;
            }
        }

        if (string.IsNullOrWhiteSpace(storePath))
        {
            stderr.WriteLine("--store is required.");
            return CliApplication.ExitInvalid;
        }

        DpapiCommitmentStore store = new(storePath);
        if (!string.IsNullOrWhiteSpace(scanTimelinePath))
        {
            DpapiTimelineStore timelineStore = new(scanTimelinePath);
            CommitmentTracker tracker = new(store);
            _ = tracker.ScanTimeline(timelineStore);
        }

        IReadOnlyList<CommitmentRecord> items = store.List(includeClosed);

        using StreamWriter writer = CreateWriter(stdout);
        writer.WriteLine($"commitments={items.Count.ToString(CultureInfo.InvariantCulture)}");
        foreach (CommitmentRecord item in items)
        {
            writer.WriteLine(
                $"status={item.Status} counterpart={item.Counterpart} due={item.DueHint ?? "none"} artifact={item.ArtifactReference ?? "none"} task={item.TaskSummary}");
        }

        writer.Flush();
        return CliApplication.ExitOk;
    }

    internal static int RunDigest(
        IReadOnlyList<string> args,
        Stream stdout,
        TextWriter stderr)
    {
        string? timelinePath = null;
        string? commitmentsPath = null;
        int hours = 24;

        for (int index = 1; index < args.Count; index++)
        {
            string token = args[index];
            switch (token)
            {
                case "-h":
                case "--help":
                    stderr.WriteLine("Usage: compuse digest --timeline <path> --commitments <path> [--hours <n>]");
                    return CliApplication.ExitOk;
                case "--timeline":
                    if (!TryReadNext(args, ref index, out timelinePath, stderr, "--timeline"))
                    {
                        return CliApplication.ExitInvalid;
                    }

                    break;
                case "--commitments":
                    if (!TryReadNext(args, ref index, out commitmentsPath, stderr, "--commitments"))
                    {
                        return CliApplication.ExitInvalid;
                    }

                    break;
                case "--hours":
                    if (!TryReadNext(args, ref index, out string? hoursText, stderr, "--hours")
                        || !int.TryParse(hoursText, NumberStyles.Integer, CultureInfo.InvariantCulture, out hours)
                        || hours <= 0)
                    {
                        stderr.WriteLine("--hours must be a positive integer.");
                        return CliApplication.ExitInvalid;
                    }

                    break;
                default:
                    stderr.WriteLine($"Unknown digest option: {token}");
                    return CliApplication.ExitInvalid;
            }
        }

        if (string.IsNullOrWhiteSpace(timelinePath) || string.IsNullOrWhiteSpace(commitmentsPath))
        {
            stderr.WriteLine("--timeline and --commitments are required.");
            return CliApplication.ExitInvalid;
        }

        DpapiTimelineStore timelineStore = new(timelinePath);
        DpapiCommitmentStore commitmentStore = new(commitmentsPath);
        DailyDigestReport report = DailyDigestBuilder.Build(
            timelineStore,
            commitmentStore,
            lookback: TimeSpan.FromHours(hours));

        using StreamWriter writer = CreateWriter(stdout);
        writer.WriteLine(report.StandUpMarkdown);
        writer.Flush();
        return CliApplication.ExitOk;
    }

    internal static int RunWarnings(
        IReadOnlyList<string> args,
        Stream stdout,
        TextWriter stderr)
    {
        string? timelinePath = null;
        string? repoPath = null;
        int minRepeats = 3;

        for (int index = 1; index < args.Count; index++)
        {
            string token = args[index];
            switch (token)
            {
                case "-h":
                case "--help":
                    stderr.WriteLine("Usage: compuse warnings [--timeline <path>] [--repo <path>] [--min-repeats <n>]");
                    return CliApplication.ExitOk;
                case "--timeline":
                    if (!TryReadNext(args, ref index, out timelinePath, stderr, "--timeline"))
                    {
                        return CliApplication.ExitInvalid;
                    }

                    break;
                case "--repo":
                    if (!TryReadNext(args, ref index, out repoPath, stderr, "--repo"))
                    {
                        return CliApplication.ExitInvalid;
                    }

                    break;
                case "--min-repeats":
                    if (!TryReadNext(args, ref index, out string? repText, stderr, "--min-repeats")
                        || !int.TryParse(repText, NumberStyles.Integer, CultureInfo.InvariantCulture, out minRepeats)
                        || minRepeats < 2)
                    {
                        stderr.WriteLine("--min-repeats must be an integer >= 2.");
                        return CliApplication.ExitInvalid;
                    }

                    break;
                default:
                    stderr.WriteLine($"Unknown warnings option: {token}");
                    return CliApplication.ExitInvalid;
            }
        }

        if (string.IsNullOrWhiteSpace(timelinePath) && string.IsNullOrWhiteSpace(repoPath))
        {
            stderr.WriteLine("At least one of --timeline or --repo is required.");
            return CliApplication.ExitInvalid;
        }

        List<CompanionWarning> warnings = [];
        if (!string.IsNullOrWhiteSpace(timelinePath))
        {
            DpapiTimelineStore timelineStore = new(timelinePath);
            warnings.AddRange(StuckSessionDetector.DetectRepeatedFailures(
                timelineStore,
                minimumRepeats: minRepeats));
        }

        if (!string.IsNullOrWhiteSpace(repoPath))
        {
            IReadOnlyList<GitWorktreeState> worktrees = GitCollisionDetector.InspectRepositoryWorktrees(repoPath);
            warnings.AddRange(GitCollisionDetector.DetectFileOverlaps(worktrees, DateTimeOffset.UtcNow));
        }

        using StreamWriter writer = CreateWriter(stdout);
        writer.WriteLine($"warnings={warnings.Count.ToString(CultureInfo.InvariantCulture)}");
        foreach (CompanionWarning warning in warnings)
        {
            writer.WriteLine($"kind={warning.Kind} subject={warning.Subject} detail={warning.Detail}");
        }

        writer.Flush();
        return CliApplication.ExitOk;
    }

    internal static int RunDiscoverRoutines(
        IReadOnlyList<string> args,
        Stream stdout,
        TextWriter stderr)
    {
        string? datasetPath = null;
        int minOccurrences = 2;

        for (int index = 1; index < args.Count; index++)
        {
            string token = args[index];
            switch (token)
            {
                case "-h":
                case "--help":
                    stderr.WriteLine("Usage: compuse discover-routines --dataset <jsonl-path> [--min-occurrences <n>]");
                    return CliApplication.ExitOk;
                case "--dataset":
                    if (!TryReadNext(args, ref index, out datasetPath, stderr, "--dataset"))
                    {
                        return CliApplication.ExitInvalid;
                    }

                    break;
                case "--min-occurrences":
                    if (!TryReadNext(args, ref index, out string? minText, stderr, "--min-occurrences")
                        || !int.TryParse(minText, NumberStyles.Integer, CultureInfo.InvariantCulture, out minOccurrences)
                        || minOccurrences < 2)
                    {
                        stderr.WriteLine("--min-occurrences must be an integer >= 2.");
                        return CliApplication.ExitInvalid;
                    }

                    break;
                default:
                    stderr.WriteLine($"Unknown discover-routines option: {token}");
                    return CliApplication.ExitInvalid;
            }
        }

        if (string.IsNullOrWhiteSpace(datasetPath))
        {
            stderr.WriteLine("--dataset is required.");
            return CliApplication.ExitInvalid;
        }

        IReadOnlyList<TraceDatasetRecord> records = TraceDatasetExporter.LoadJsonl(datasetPath);
        IReadOnlyList<RoutineCandidate> candidates = RoutineDiscoveryEngine.Discover(records, minOccurrences);

        using StreamWriter writer = CreateWriter(stdout);
        writer.WriteLine($"candidates={candidates.Count.ToString(CultureInfo.InvariantCulture)}");
        foreach (RoutineCandidate candidate in candidates)
        {
            writer.WriteLine(
                $"id={candidate.SuggestedId} count={candidate.OccurrenceCount.ToString(CultureInfo.InvariantCulture)} external={candidate.ContainsExternalEffect} steps={string.Join(" -> ", candidate.StepSummaries)}");
        }

        writer.Flush();
        return CliApplication.ExitOk;
    }

    private static bool TryReadNext(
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

    private static bool TryParseState(string raw, out SessionAttentionState state)
    {
        switch (raw.Trim().ToLowerInvariant())
        {
            case "idle":
                state = SessionAttentionState.Idle;
                return true;
            case "running":
                state = SessionAttentionState.Running;
                return true;
            case "finished":
                state = SessionAttentionState.Finished;
                return true;
            case "failed":
                state = SessionAttentionState.Failed;
                return true;
            case "waiting_for_input":
            case "waitingforinput":
                state = SessionAttentionState.WaitingForInput;
                return true;
            case "waiting_for_approval":
            case "waitingforapproval":
                state = SessionAttentionState.WaitingForApproval;
                return true;
            default:
                state = SessionAttentionState.Idle;
                return false;
        }
    }

    private static StreamWriter CreateWriter(Stream stdout) =>
        new(stdout, new UTF8Encoding(encoderShouldEmitUTF8Identifier: false), leaveOpen: true);
}
