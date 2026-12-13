using System.Net;
using System.Text;
using System.Text.Json;

namespace Compuse.Observer.Tests;

[TestClass]
public sealed class IndexedStoreAndInterpreterTests
{
    [TestMethod]
    public void WindowTextDifferReturnsOnlyNewContentAndSuppressesDuplicates()
    {
        WindowTextDiffer differ = new();

        Assert.AreEqual("line 1", differ.ComputeDelta(10, 100, "line 1"));
        Assert.AreEqual(string.Empty, differ.ComputeDelta(10, 100, "line 1"));
        Assert.AreEqual("line 2", differ.ComputeDelta(10, 100, "line 1\nline 2"));
    }

    [TestMethod]
    public void IndexedDpapiTimelineStoreSupportsFuzzyRecallEncryptionAndRetentionPruning()
    {
        string path = Path.Combine(Path.GetTempPath(), $"compuse-indexed-{Guid.NewGuid():N}.dpapi");
        try
        {
            IndexedDpapiTimelineStore store = new(path);
            DateTimeOffset now = new(2026, 12, 13, 12, 0, 0, TimeSpan.Zero);

            store.Append(new TimelineEntry(
                Guid.NewGuid(),
                now.AddDays(-45),
                "WindowsTerminal",
                "Old Build",
                "legacy",
                "Old expired staging failure"));

            store.Append(new TimelineEntry(
                Guid.NewGuid(),
                now.AddHours(-2),
                "WindowsTerminal",
                "Staging Deploy",
                "backend",
                "Staging deployment failed with timeout error on Tuesday api_key=sk-12345678901234567890"));

            string raw = File.ReadAllText(path, Encoding.UTF8);
            Assert.IsFalse(raw.Contains("Staging deployment", StringComparison.Ordinal));
            Assert.IsFalse(raw.Contains("sk-12345678901234567890", StringComparison.Ordinal));

            IReadOnlyList<TimelineEntry> fuzzy = store.Recall("staging error Tuesday");
            Assert.AreEqual(2, fuzzy.Count);
            Assert.AreEqual("Staging Deploy", fuzzy[0].WindowTitle);
            Assert.IsFalse(fuzzy[0].RedactedText.Contains("sk-12345678901234567890", StringComparison.Ordinal));

            int pruned = store.PruneOlderThan(now.AddDays(-30));
            Assert.AreEqual(1, pruned);
            Assert.AreEqual(1, store.EntryCount);

            IndexedDpapiTimelineStore reloaded = new(path);
            Assert.AreEqual(1, reloaded.EntryCount);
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
    public async Task LocalLlmInterpreterUsesModelWhenAvailableAndFallsBackWhenOffline()
    {
        string llmJson = JsonSerializer.Serialize(new
        {
            choices = new[]
            {
                new
                {
                    message = new
                    {
                        role = "assistant",
                        content = "{\"attention_state\":\"waiting_for_input\",\"workstream\":\"video-edit\",\"task_summary\":\"Trim clip\",\"due_hint\":\"by Friday\",\"artifact\":\"intro.mp4\",\"indicates_closure\":false}"
                    }
                }
            }
        });

        TimelineEntry entry = new(
            Guid.NewGuid(),
            DateTimeOffset.UtcNow,
            "Teams",
            "Alex",
            null,
            "Could you trim intro.mp4 and send it by Friday?");

        using HttpClient onlineClient = new(new StubHandler(HttpStatusCode.OK, llmJson));
        using LocalLlmObserverInterpreter online = new(new Uri("http://localhost:11434/v1/chat/completions"), "phi4-mini", httpClient: onlineClient);
        InterpretedObservation interpreted = await online.InterpretAsync(entry, CancellationToken.None);

        Assert.IsTrue(interpreted.UsedLocalModel);
        Assert.AreEqual("video-edit", interpreted.Workstream);
        Assert.AreEqual("by Friday", interpreted.DueHint);
        Assert.AreEqual("intro.mp4", interpreted.ArtifactReference);

        using HttpClient offlineClient = new(new StubHandler(HttpStatusCode.ServiceUnavailable, "{}"));
        using LocalLlmObserverInterpreter offline = new(new Uri("http://localhost:11434/v1/chat/completions"), "phi4-mini", httpClient: offlineClient);
        InterpretedObservation fallback = await offline.InterpretAsync(entry, CancellationToken.None);

        Assert.IsFalse(fallback.UsedLocalModel);
        Assert.AreEqual("by Friday", fallback.DueHint);
        Assert.AreEqual("intro.mp4", fallback.ArtifactReference);
    }

    private sealed class StubHandler : HttpMessageHandler
    {
        private readonly HttpStatusCode _status;
        private readonly string _body;

        public StubHandler(HttpStatusCode status, string body)
        {
            _status = status;
            _body = body;
        }

        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken) =>
            Task.FromResult(new HttpResponseMessage(_status)
            {
                Content = new StringContent(_body, Encoding.UTF8, "application/json")
            });
    }
}
