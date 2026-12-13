namespace Compuse.Observer.Tests;

[TestClass]
public sealed class JudgmentEnginesTests
{
    [TestMethod]
    public void CollisionDriftDetectorFlagsSimultaneousSessionsOnSameWorkspace()
    {
        DateTimeOffset now = new(2026, 12, 13, 14, 0, 0, TimeSpan.Zero);
        SessionQueueItem[] queue =
        [
            new(101, 1001, "Code", "CompuseAgent - Program.cs", SessionAttentionState.Running, 20, "In progress", now),
            new(202, 2002, "WindowsTerminal", "CompuseAgent - pwsh", SessionAttentionState.WaitingForApproval, 100, "Waiting", now),
            new(303, 3003, "Code", "OtherRepo - README.md", SessionAttentionState.Running, 20, "In progress", now)
        ];

        IReadOnlyList<CompanionWarning> warnings = CollisionDriftDetector.DetectCollisions(queue, now);

        Assert.AreEqual(1, warnings.Count);
        Assert.AreEqual(CompanionWarningKind.WorkspaceCollision, warnings[0].Kind);
        Assert.AreEqual("CompuseAgent", warnings[0].Subject);
    }

    [TestMethod]
    public void StuckSessionDetectorFlagsLongWaitingSessionsAndRepeatedFailures()
    {
        string path = Path.Combine(Path.GetTempPath(), $"compuse-stuck-{Guid.NewGuid():N}.dpapi");
        try
        {
            DateTimeOffset now = new(2026, 12, 13, 15, 0, 0, TimeSpan.Zero);
            SessionQueueItem[] queue =
            [
                new(101, 1001, "WindowsTerminal", "Deploy", SessionAttentionState.WaitingForApproval, 100, "Approve?", now.AddMinutes(-12)),
                new(202, 2002, "WindowsTerminal", "Fresh", SessionAttentionState.WaitingForInput, 90, "Input?", now.AddMinutes(-1))
            ];

            IReadOnlyList<CompanionWarning> stuck = StuckSessionDetector.DetectStuckSessions(queue, TimeSpan.FromMinutes(5), now);
            Assert.AreEqual(1, stuck.Count);
            Assert.AreEqual(CompanionWarningKind.StuckSession, stuck[0].Kind);
            Assert.AreEqual("Deploy", stuck[0].Subject);

            DpapiTimelineStore timeline = new(path);
            timeline.Append(new TimelineEntry(Guid.NewGuid(), now.AddMinutes(-10), "WindowsTerminal", "Build", null, "Build failed: error CS1002"));
            timeline.Append(new TimelineEntry(Guid.NewGuid(), now.AddMinutes(-7), "WindowsTerminal", "Build", null, "Build failed: error CS1002"));
            timeline.Append(new TimelineEntry(Guid.NewGuid(), now.AddMinutes(-3), "WindowsTerminal", "Build", null, "Build failed: error CS1002"));

            IReadOnlyList<CompanionWarning> repeated = StuckSessionDetector.DetectRepeatedFailures(timeline, TimeSpan.FromMinutes(30), minimumRepeats: 3, nowUtc: now);
            Assert.AreEqual(1, repeated.Count);
            Assert.AreEqual(CompanionWarningKind.RepeatedFailure, repeated[0].Kind);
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
    public void DailyDigestBuilderGeneratesStandUpDraftFromTimelineAndCommitments()
    {
        string timelinePath = Path.Combine(Path.GetTempPath(), $"compuse-dig-tl-{Guid.NewGuid():N}.dpapi");
        string commitmentsPath = Path.Combine(Path.GetTempPath(), $"compuse-dig-cm-{Guid.NewGuid():N}.dpapi");
        try
        {
            DateTimeOffset now = new(2026, 12, 13, 18, 0, 0, TimeSpan.Zero);
            DpapiTimelineStore timeline = new(timelinePath);
            DpapiCommitmentStore commitments = new(commitmentsPath);

            timeline.Append(new TimelineEntry(Guid.NewGuid(), now.AddHours(-3), "Code", "CompuseAgent", "CompuseAgent", "Build succeeded"));

            commitments.Upsert(new CommitmentRecord(
                Guid.NewGuid(),
                "you",
                "Alex",
                "Send finished 60s cut",
                "clip.mp4",
                "by Friday",
                "Teams",
                "Chat with Alex",
                CommitmentStatus.ClosedByObservation,
                now.AddHours(-5),
                now.AddHours(-1),
                "Sent the finished clip.mp4"));

            commitments.Upsert(new CommitmentRecord(
                Guid.NewGuid(),
                "you",
                "Sam",
                "Review PR #19",
                null,
                "by tomorrow",
                "Edge",
                "GitHub PR #19",
                CommitmentStatus.Open,
                now.AddHours(-2)));

            DailyDigestReport digest = DailyDigestBuilder.Build(timeline, commitments, nowUtc: now);

            Assert.AreEqual(1, digest.ObservedEventsCount);
            Assert.AreEqual(1, digest.ClosedCommitments.Count);
            Assert.AreEqual(1, digest.OpenCommitments.Count);
            Assert.IsTrue(digest.StandUpMarkdown.Contains("## Done", StringComparison.Ordinal));
            Assert.IsTrue(digest.StandUpMarkdown.Contains("Alex", StringComparison.Ordinal));
            Assert.IsTrue(digest.StandUpMarkdown.Contains("## Open Commitments", StringComparison.Ordinal));
            Assert.IsTrue(digest.StandUpMarkdown.Contains("Sam", StringComparison.Ordinal));
        }
        finally
        {
            if (File.Exists(timelinePath))
            {
                File.Delete(timelinePath);
            }

            if (File.Exists(commitmentsPath))
            {
                File.Delete(commitmentsPath);
            }
        }
    }
}
