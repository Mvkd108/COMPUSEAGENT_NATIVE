using System.Text;

namespace Compuse.Observer.Tests;

[TestClass]
public sealed class CompanionLayerTests
{
    [TestMethod]
    public void WindowsUiaEventObserverDoesNotStartWhenDisabledAndStartsStopsCleanlyWhenEnabled()
    {
        using WindowsUiaEventObserver observer = new();
        observer.StartObserving(new ObserverPolicy(isEnabled: false), static _ => { });
        Assert.IsFalse(observer.IsRunning);

        observer.StartObserving(ObserverPolicy.DefaultDeveloperSwitchboard(isEnabled: true), static _ => { });
        Assert.IsTrue(observer.IsRunning);

        observer.UpdatePolicy(ObserverPolicy.DefaultDeveloperSwitchboard(isEnabled: true, isPaused: true));
        observer.StopObserving();
        Assert.IsFalse(observer.IsRunning);
    }

    [TestMethod]
    public async Task AgentHookStoreEncryptsRedactsAndMergesIntoSessionSwitchboard()
    {
        string path = Path.Combine(Path.GetTempPath(), $"compuse-hooks-{Guid.NewGuid():N}.dpapi");
        try
        {
            DpapiAgentHookStore hookStore = new(path);
            DateTimeOffset t1 = new(2026, 12, 13, 10, 0, 0, TimeSpan.Zero);
            DateTimeOffset t2 = t1.AddMinutes(1);

            hookStore.Record(new AgentHookEvent(
                "claude-1",
                "claude-code",
                1234,
                "Repo A",
                SessionAttentionState.Running,
                "Running tests",
                "compuse",
                t1));

            hookStore.Record(new AgentHookEvent(
                "claude-1",
                "claude-code",
                1234,
                "Repo A",
                SessionAttentionState.WaitingForApproval,
                "Approve deploy token=ghp_123456789012345678901234567890",
                "compuse",
                t2));

            string rawDisk = File.ReadAllText(path, Encoding.UTF8);
            Assert.IsFalse(rawDisk.Contains("ghp_123456789012345678901234567890", StringComparison.Ordinal));
            Assert.IsFalse(rawDisk.Contains("Approve deploy", StringComparison.Ordinal));

            IReadOnlyList<AgentHookEvent> latest = hookStore.GetLatestPerSession();
            Assert.AreEqual(1, latest.Count);
            Assert.AreEqual(SessionAttentionState.WaitingForApproval, latest[0].State);
            Assert.IsFalse(latest[0].Reason.Contains("ghp_123456789012345678901234567890", StringComparison.Ordinal));

            SessionSwitchboard switchboard = new(new EmptyWindowSource(), hookStore: hookStore);
            ObserverPolicy policy = ObserverPolicy.DefaultDeveloperSwitchboard(isEnabled: true);
            IReadOnlyList<SessionQueueItem> queue = await switchboard.PollQueueAsync(policy, CancellationToken.None);

            Assert.AreEqual(1, queue.Count);
            Assert.AreEqual(100, queue[0].Priority);
            Assert.AreEqual("hook:claude-code", queue[0].ProcessName);
            Assert.AreEqual(SessionAttentionState.WaitingForApproval, queue[0].State);
        }
        finally
        {
            if (File.Exists(path))
            {
                File.Delete(path);
            }
        }
    }

    [TestMethod]
    public void ContextResumerBuildsSnapshotForProjectWorkstream()
    {
        string path = Path.Combine(Path.GetTempPath(), $"compuse-resume-{Guid.NewGuid():N}.dpapi");
        try
        {
            DpapiTimelineStore store = new(path);
            DateTimeOffset now = new(2026, 12, 13, 12, 0, 0, TimeSpan.Zero);

            store.Append(new TimelineEntry(
                Guid.NewGuid(),
                now.AddMinutes(-10),
                "Code",
                "CompuseAgent - AgentTaskRunner.cs",
                "CompuseAgent",
                "Building solution"));
            store.Append(new TimelineEntry(
                Guid.NewGuid(),
                now.AddMinutes(-2),
                "WindowsTerminal",
                "CompuseAgent - pwsh",
                "CompuseAgent",
                "Build failed: error CS0103 in StdioMcpToolClient"));

            ContextResumeSnapshot snapshot = ContextResumer.BuildResume(store, "CompuseAgent");

            Assert.AreEqual(2, snapshot.MatchCount);
            Assert.AreEqual("WindowsTerminal", snapshot.LastProcessName);
            Assert.AreEqual(SessionAttentionState.Failed, snapshot.LastAttentionState);
            Assert.AreEqual(2, snapshot.ActiveProcesses.Count);
            Assert.IsTrue(snapshot.IsUntrustedScreenData);
        }
        finally
        {
            if (File.Exists(path))
            {
                File.Delete(path);
            }
        }
    }

    [TestMethod]
    public void CommitmentTrackerDetectsRequestAndClosesLoopFromObservedEvidence()
    {
        string timelinePath = Path.Combine(Path.GetTempPath(), $"compuse-tl-{Guid.NewGuid():N}.dpapi");
        string commitmentPath = Path.Combine(Path.GetTempPath(), $"compuse-cm-{Guid.NewGuid():N}.dpapi");
        try
        {
            DpapiTimelineStore timeline = new(timelinePath);
            DpapiCommitmentStore commitmentStore = new(commitmentPath);
            DateTimeOffset t1 = new(2026, 12, 10, 9, 0, 0, TimeSpan.Zero);
            DateTimeOffset t2 = new(2026, 12, 11, 15, 30, 0, TimeSpan.Zero);

            timeline.Append(new TimelineEntry(
                Guid.NewGuid(),
                t1,
                "Teams",
                "Chat with Alex",
                "video-editing",
                "Cut this to 60 seconds, add captions for clip_final.mp4, need it by Friday. Bearer supersecrettoken123"));

            CommitmentTracker tracker = new(commitmentStore);
            _ = tracker.ScanTimeline(timeline);

            IReadOnlyList<CommitmentRecord> openAfterRequest = commitmentStore.List(includeClosed: false);
            Assert.AreEqual(1, openAfterRequest.Count);
            Assert.AreEqual("by Friday", openAfterRequest[0].DueHint);
            Assert.AreEqual("clip_final.mp4", openAfterRequest[0].ArtifactReference);
            Assert.AreEqual(CommitmentStatus.Open, openAfterRequest[0].Status);
            Assert.IsFalse(openAfterRequest[0].TaskSummary.Contains("supersecrettoken123", StringComparison.Ordinal));

            string rawDisk = File.ReadAllText(commitmentPath, Encoding.UTF8);
            Assert.IsFalse(rawDisk.Contains("clip_final.mp4", StringComparison.Ordinal));
            Assert.IsFalse(rawDisk.Contains("supersecrettoken123", StringComparison.Ordinal));

            timeline.Append(new TimelineEntry(
                Guid.NewGuid(),
                t2,
                "Teams",
                "Chat with Alex",
                "video-editing",
                "Here's the finished video clip_final.mp4 with captions."));

            _ = tracker.ScanTimeline(timeline);

            Assert.AreEqual(0, commitmentStore.List(includeClosed: false).Count);
            IReadOnlyList<CommitmentRecord> all = commitmentStore.List(includeClosed: true);
            Assert.AreEqual(1, all.Count);
            Assert.AreEqual(CommitmentStatus.ClosedByObservation, all[0].Status);
            Assert.AreEqual(t2, all[0].ClosedAtUtc);
            Assert.IsNotNull(all[0].ClosureEvidence);
        }
        finally
        {
            if (File.Exists(timelinePath))
            {
                File.Delete(timelinePath);
            }

            if (File.Exists(commitmentPath))
            {
                File.Delete(commitmentPath);
            }
        }
    }

    private sealed class EmptyWindowSource : IWindowTextSource
    {
        public Task<IReadOnlyList<ObservedWindowText>> CaptureAllowedWindowsAsync(
            ObserverPolicy policy,
            CancellationToken cancellationToken) => Task.FromResult<IReadOnlyList<ObservedWindowText>>([]);
    }
}
