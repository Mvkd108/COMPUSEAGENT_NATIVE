using Compuse.Contracts;

namespace Compuse.AgentLoop.Tests;

[TestClass]
public sealed class TraceDatasetExporterTests
{
    [TestMethod]
    public void AppendLoadAndEvaluateDatasetPassesWhenEvalGateSatisfied()
    {
        string path = Path.Combine(Path.GetTempPath(), $"compuse-dataset-{Guid.NewGuid():N}.jsonl");
        try
        {
            DateTimeOffset now = DateTimeOffset.UtcNow;
            List<VerifiedTraceEntry> entries =
            [
                new(0, "Download file", AgentActionRisk.LocalMutating, OperationOutcome.Committed, "file_downloaded", "Saved draft", ConfirmationGranted: false, now),
                new(1, "Send reply", AgentActionRisk.ExternalEffect, OperationOutcome.Committed, "message_sent", "Sent to Alex", ConfirmationGranted: true, now.AddSeconds(1))
            ];

            AgentTaskReport report = new(
                OperationResult.Committed(
                    CorrelationId.New(),
                    [new VerificationEvidence(VerificationEvidenceKind.ExternalSideEffectObservation, "message_sent", "Sent", now.AddSeconds(1))]),
                entries);

            int written = TraceDatasetExporter.AppendJsonl(
                path,
                "Deliver draft to Alex",
                report,
                redactText: static text => text.Replace("Alex", "[CLIENT]", StringComparison.Ordinal));

            Assert.AreEqual(2, written);

            IReadOnlyList<TraceDatasetRecord> loaded = TraceDatasetExporter.LoadJsonl(path);
            Assert.AreEqual(2, loaded.Count);
            Assert.AreEqual("Deliver draft to [CLIENT]", loaded[0].Goal);
            Assert.AreEqual("Sent to [CLIENT]", loaded[1].ObservedEffectDetail);

            DatasetEvalReport eval = DatasetEvalGate.Evaluate(
                loaded,
                new DatasetEvalGateOptions(MinimumTotalSamples: 2, MinimumCommitRate: 0.90));

            Assert.IsTrue(eval.Passed);
            Assert.AreEqual(2, eval.TotalSamples);
            Assert.AreEqual(2, eval.CommittedSamples);
            Assert.AreEqual(0, eval.UnverifiedCommitViolations);
            Assert.AreEqual(0, eval.UnconfirmedExternalViolations);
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
    public void DatasetEvalGateFailsClosedOnUnverifiedOrUnconfirmedExternalCommits()
    {
        DateTimeOffset now = DateTimeOffset.UtcNow;
        TraceDatasetRecord[] badRecords =
        [
            new("c1", "Goal", 0, "Write", AgentActionRisk.LocalMutating, OperationOutcome.Committed, ObservedEffectCode: null, "No proof", ConfirmationGranted: false, now),
            new("c1", "Goal", 1, "Send", AgentActionRisk.ExternalEffect, OperationOutcome.Committed, "sent", "Sent without gate", ConfirmationGranted: false, now)
        ];

        DatasetEvalReport eval = DatasetEvalGate.Evaluate(
            badRecords,
            new DatasetEvalGateOptions(MinimumTotalSamples: 5, MinimumCommitRate: 0.80));

        Assert.IsFalse(eval.Passed);
        Assert.AreEqual(1, eval.UnverifiedCommitViolations);
        Assert.AreEqual(1, eval.UnconfirmedExternalViolations);
        Assert.AreEqual(3, eval.FailureReasons.Count);
    }
}
