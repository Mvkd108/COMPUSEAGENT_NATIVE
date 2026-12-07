namespace Compuse.Observer.Tests;

[TestClass]
public sealed class ObserverTests
{
    [TestMethod]
    public void ObserverPolicyIsOffByDefaultAndExclusionBeatsAllowlist()
    {
        ObserverPolicy defaultPolicy = ObserverPolicy.DefaultDeveloperSwitchboard();
        Assert.IsFalse(defaultPolicy.IsEnabled);
        Assert.IsFalse(defaultPolicy.IsProcessObserved("WindowsTerminal"));

        ObserverPolicy pausedPolicy = ObserverPolicy.DefaultDeveloperSwitchboard(isEnabled: true, isPaused: true);
        Assert.IsFalse(pausedPolicy.IsProcessObserved("WindowsTerminal"));

        ObserverPolicy excludedPolicy = new(
            isEnabled: true,
            isPaused: false,
            allowedProcessNames: ["WindowsTerminal", "Code"],
            excludedProcessNames: ["Code"]);

        Assert.IsTrue(excludedPolicy.IsProcessObserved("WindowsTerminal"));
        Assert.IsFalse(excludedPolicy.IsProcessObserved("Code"));
        Assert.IsFalse(excludedPolicy.IsProcessObserved("Notepad"));
    }

    [TestMethod]
    public void TextRedactorScrubsPasswordsAndSecretsBeforeStorage()
    {
        RedactionResult password = TextRedactor.Redact("super-secret-pass", isPasswordField: true);
        Assert.AreEqual(TextRedactor.PasswordPlaceholder, password.RedactedText);
        Assert.AreEqual(1, password.RedactionCount);

        string raw = "Using sk-proj-1234567890abcdef1234567890 and Bearer tok_abc123XYZ and password=hunter2";
        RedactionResult scrubbed = TextRedactor.Redact(raw);

        Assert.IsFalse(scrubbed.RedactedText.Contains("sk-proj-1234567890abcdef1234567890", StringComparison.Ordinal));
        Assert.IsFalse(scrubbed.RedactedText.Contains("tok_abc123XYZ", StringComparison.Ordinal));
        Assert.IsFalse(scrubbed.RedactedText.Contains("hunter2", StringComparison.Ordinal));
        Assert.IsTrue(scrubbed.RedactionCount >= 3);
    }

    [TestMethod]
    public void DpapiTimelineStoreEncryptsOnDiskAndSupportsFilteredRecall()
    {
        string tempDir = Path.Combine(Path.GetTempPath(), $"compuse-timeline-{Guid.NewGuid():N}");
        string storePath = Path.Combine(tempDir, "timeline.dpapi");
        try
        {
            DpapiTimelineStore store = new(storePath);
            DateTimeOffset t1 = DateTimeOffset.UtcNow.AddMinutes(-5);
            DateTimeOffset t2 = DateTimeOffset.UtcNow;

            store.Append(new TimelineEntry(
                Guid.NewGuid(),
                t1,
                "WindowsTerminal",
                "billing-service",
                "billing",
                "Staging error CS0103 with token=ghp_123456789012345678901234567890"));
            store.Append(new TimelineEntry(
                Guid.NewGuid(),
                t2,
                "Code",
                "frontend",
                "web",
                "All tests passed"));

            string rawDisk = File.ReadAllText(storePath);
            Assert.IsFalse(rawDisk.Contains("Staging error CS0103", StringComparison.Ordinal));
            Assert.IsFalse(rawDisk.Contains("ghp_123456789012345678901234567890", StringComparison.Ordinal));

            IReadOnlyList<TimelineEntry> hits = store.Recall(query: "CS0103", processName: "WindowsTerminal");
            Assert.AreEqual(1, hits.Count);
            Assert.IsTrue(hits[0].IsUntrustedScreenData);
            Assert.IsFalse(hits[0].RedactedText.Contains("ghp_123456789012345678901234567890", StringComparison.Ordinal));
        }
        finally
        {
            if (Directory.Exists(tempDir))
            {
                Directory.Delete(tempDir, recursive: true);
            }
        }
    }

    [TestMethod]
    public async Task SessionSwitchboardPrioritizesApprovalsOverFailuresAndRunning()
    {
        DateTimeOffset now = DateTimeOffset.UtcNow;
        FakeWindowTextSource source = new(
            [
                new ObservedWindowText(1, 10, "WindowsTerminal", null, "api-server", "Building solution...", now),
                new ObservedWindowText(2, 20, "WindowsTerminal", null, "payments", "Build FAILED: exit code 1", now),
                new ObservedWindowText(3, 30, "Code", null, "billing-service", "Permission required: approve migration? [y/N]", now),
                new ObservedWindowText(4, 40, "NotAllowedApp", null, "chat", "approve?", now)
            ]);

        SessionSwitchboard switchboard = new(source);

        ObserverPolicy disabled = ObserverPolicy.DefaultDeveloperSwitchboard(isEnabled: false);
        IReadOnlyList<SessionQueueItem> empty = await switchboard.PollQueueAsync(disabled, CancellationToken.None);
        Assert.AreEqual(0, empty.Count);

        ObserverPolicy enabled = ObserverPolicy.DefaultDeveloperSwitchboard(isEnabled: true);
        IReadOnlyList<SessionQueueItem> queue = await switchboard.PollQueueAsync(enabled, CancellationToken.None);

        Assert.AreEqual(3, queue.Count);
        Assert.AreEqual("billing-service", queue[0].WindowTitle);
        Assert.AreEqual(SessionAttentionState.WaitingForApproval, queue[0].State);
        Assert.AreEqual("payments", queue[1].WindowTitle);
        Assert.AreEqual(SessionAttentionState.Failed, queue[1].State);
        Assert.AreEqual("api-server", queue[2].WindowTitle);
        Assert.AreEqual(SessionAttentionState.Running, queue[2].State);
    }

    private sealed class FakeWindowTextSource : IWindowTextSource
    {
        private readonly IReadOnlyList<ObservedWindowText> _windows;

        public FakeWindowTextSource(IReadOnlyList<ObservedWindowText> windows)
        {
            _windows = windows;
        }

        public Task<IReadOnlyList<ObservedWindowText>> CaptureAllowedWindowsAsync(
            ObserverPolicy policy,
            CancellationToken cancellationToken) =>
            Task.FromResult(_windows);
    }
}
