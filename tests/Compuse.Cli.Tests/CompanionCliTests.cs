using System.Text;
using Compuse.AgentLoop;
using Compuse.Contracts;
using Compuse.Observer;

namespace Compuse.Cli.Tests;

[TestClass]
public sealed class CompanionCliTests
{
    [TestMethod]
    public async Task HookResumeRecallAndCommitmentsCommandsWorkEndToEnd()
    {
        string tempDir = Path.Combine(Path.GetTempPath(), $"compuse-cli-companion-{Guid.NewGuid():N}");
        _ = Directory.CreateDirectory(tempDir);
        string hooksPath = Path.Combine(tempDir, "hooks.dpapi");
        string timelinePath = Path.Combine(tempDir, "timeline.dpapi");
        string commitmentsPath = Path.Combine(tempDir, "commitments.dpapi");

        try
        {
            (int hookExit, string hookOut, _) = await RunCliAsync(
                ["hook", "--file", hooksPath, "--session", "codex-7", "--source", "codex", "--state", "waiting_for_approval", "--title", "PR #42", "--reason", "Approve merge"]);
            Assert.AreEqual(CliApplication.ExitOk, hookExit);
            Assert.IsTrue(hookOut.Contains("outcome=recorded", StringComparison.Ordinal));
            Assert.IsTrue(hookOut.Contains("state=WaitingForApproval", StringComparison.Ordinal));

            DpapiTimelineStore timeline = new(timelinePath);
            DateTimeOffset t1 = new(2026, 12, 12, 10, 0, 0, TimeSpan.Zero);
            timeline.Append(new TimelineEntry(
                Guid.NewGuid(),
                t1,
                "Teams",
                "Client Alex",
                "video-proj",
                "Can you cut intro.mp4 to 60s, need it by Friday?"));

            (int recallExit, string recallOut, _) = await RunCliAsync(
                ["recall", "--timeline", timelinePath, "--query", "intro.mp4"]);
            Assert.AreEqual(CliApplication.ExitOk, recallExit);
            Assert.IsTrue(recallOut.Contains("matches=1", StringComparison.Ordinal));

            (int resumeExit, string resumeOut, _) = await RunCliAsync(
                ["resume", "--timeline", timelinePath, "--query", "video-proj"]);
            Assert.AreEqual(CliApplication.ExitOk, resumeExit);
            Assert.IsTrue(resumeOut.Contains("matches=1", StringComparison.Ordinal));
            Assert.IsTrue(resumeOut.Contains("last_process=Teams", StringComparison.Ordinal));

            (int openCommitExit, string openCommitOut, _) = await RunCliAsync(
                ["commitments", "--store", commitmentsPath, "--scan-timeline", timelinePath]);
            Assert.AreEqual(CliApplication.ExitOk, openCommitExit);
            Assert.IsTrue(openCommitOut.Contains("commitments=1", StringComparison.Ordinal));
            Assert.IsTrue(openCommitOut.Contains("status=Open", StringComparison.Ordinal));
            Assert.IsTrue(openCommitOut.Contains("due=by Friday", StringComparison.Ordinal));

            timeline.Append(new TimelineEntry(
                Guid.NewGuid(),
                t1.AddHours(4),
                "Teams",
                "Client Alex",
                "video-proj",
                "Sent the finished intro.mp4!"));

            (int closedCommitExit, string closedCommitOut, _) = await RunCliAsync(
                ["commitments", "--store", commitmentsPath, "--scan-timeline", timelinePath, "--all"]);
            Assert.AreEqual(CliApplication.ExitOk, closedCommitExit);
            Assert.IsTrue(closedCommitOut.Contains("status=ClosedByObservation", StringComparison.Ordinal));

            (int digestExit, string digestOut, _) = await RunCliAsync(
                ["digest", "--timeline", timelinePath, "--commitments", commitmentsPath, "--hours", "48"]);
            Assert.AreEqual(CliApplication.ExitOk, digestExit);
            Assert.IsTrue(digestOut.Contains("# Daily Digest", StringComparison.Ordinal));

            string datasetPath = Path.Combine(tempDir, "traces.jsonl");
            DateTimeOffset now = DateTimeOffset.UtcNow;
            for (int run = 0; run < 2; run++)
            {
                AgentTaskReport report = new(
                    OperationResult.Committed(
                        CorrelationId.New(),
                        [new VerificationEvidence(VerificationEvidenceKind.ExternalSideEffectObservation, "sent", "Sent", now)]),
                    [
                        new(0, "Download clip", AgentActionRisk.LocalMutating, OperationOutcome.Committed, "ok", "ok", false, now),
                        new(1, "Send reply", AgentActionRisk.ExternalEffect, OperationOutcome.Committed, "sent", "sent", true, now)
                    ]);
                _ = TraceDatasetExporter.AppendJsonl(datasetPath, "Deliver clip", report);
            }

            (int discoverExit, string discoverOut, _) = await RunCliAsync(
                ["discover-routines", "--dataset", datasetPath, "--min-occurrences", "2"]);
            Assert.AreEqual(CliApplication.ExitOk, discoverExit);
            Assert.IsTrue(discoverOut.Contains("candidates=1", StringComparison.Ordinal));

            (int refusedLaunchExit, _, _) = await RunCliAsync(["launch"]);
            Assert.AreEqual(CliApplication.ExitRefused, refusedLaunchExit);

            (int launchExit, string launchOut, _) = await RunCliAsync(
                ["launch", "--enable", "--data-dir", tempDir, "--auto-exit-ms", "250"]);
            Assert.AreEqual(CliApplication.ExitOk, launchExit);
            Assert.IsTrue(launchOut.Contains("companion_status=active", StringComparison.Ordinal));
            Assert.IsTrue(launchOut.Contains("Ctrl+Alt+P", StringComparison.Ordinal));
        }
        finally
        {
            if (Directory.Exists(tempDir))
            {
                Directory.Delete(tempDir, recursive: true);
            }
        }
    }

    private static async Task<(int ExitCode, string Stdout, string Stderr)> RunCliAsync(IReadOnlyList<string> args)
    {
        using MemoryStream stdin = new();
        using MemoryStream stdout = new();
        using StringWriter stderr = new();
        int exitCode = await CliApplication.RunAsync(args, stdin, stdout, stderr, CancellationToken.None);
        string stdoutText = Encoding.UTF8.GetString(stdout.ToArray());
        return (exitCode, stdoutText, stderr.ToString());
    }
}
