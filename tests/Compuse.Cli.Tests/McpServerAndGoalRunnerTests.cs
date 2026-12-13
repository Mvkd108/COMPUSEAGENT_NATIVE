using System.Text;
using System.Text.Json;
using Compuse.Observer;

namespace Compuse.Cli.Tests;

[TestClass]
public sealed class McpServerAndGoalRunnerTests
{
    [TestMethod]
    public async Task CompuseMcpServerHandlesInitializeToolsListAndToolsCallOverStdio()
    {
        string tempDir = Path.Combine(Path.GetTempPath(), $"compuse-mcp-srv-{Guid.NewGuid():N}");
        _ = Directory.CreateDirectory(tempDir);
        try
        {
            IndexedDpapiTimelineStore timeline = new(Path.Combine(tempDir, "timeline.dpapi"));
            timeline.Append(new TimelineEntry(
                Guid.NewGuid(),
                DateTimeOffset.UtcNow,
                "Teams",
                "Alex",
                "video-edit",
                "Cut promo.mp4 to 60s, need it by Friday"));

            string inputJson = string.Join(
                "\n",
                "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}",
                "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}",
                "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\"}",
                "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/call\",\"params\":{\"name\":\"compuse_recall\",\"arguments\":{\"query\":\"promo.mp4\"}}}",
                "{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"tools/call\",\"params\":{\"name\":\"compuse_commitments\",\"arguments\":{\"scan_timeline\":true}}}",
                "{\"jsonrpc\":\"2.0\",\"id\":5,\"method\":\"tools/call\",\"params\":{\"name\":\"compuse_digest\",\"arguments\":{\"hours\":24}}}") + "\n";

            using MemoryStream stdin = new(Encoding.UTF8.GetBytes(inputJson));
            using MemoryStream stdout = new();
            using StringWriter stderr = new();

            int exitCode = await CliApplication.RunAsync(
                ["mcp", "--data-dir", tempDir],
                stdin,
                stdout,
                stderr,
                CancellationToken.None);

            Assert.AreEqual(CliApplication.ExitOk, exitCode);

            string[] lines = Encoding.UTF8.GetString(stdout.ToArray())
                .Split('\n', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);
            Assert.AreEqual(5, lines.Length);

            using JsonDocument initDoc = JsonDocument.Parse(lines[0]);
            Assert.AreEqual("compuse", initDoc.RootElement.GetProperty("result").GetProperty("serverInfo").GetProperty("name").GetString());

            using JsonDocument listDoc = JsonDocument.Parse(lines[1]);
            Assert.AreEqual(5, listDoc.RootElement.GetProperty("result").GetProperty("tools").GetArrayLength());

            using JsonDocument recallDoc = JsonDocument.Parse(lines[2]);
            Assert.AreEqual(
                "timeline_recalled",
                recallDoc.RootElement.GetProperty("result").GetProperty("structuredContent").GetProperty("verified_observation_code").GetString());

            using JsonDocument commitDoc = JsonDocument.Parse(lines[3]);
            Assert.AreEqual(
                1,
                commitDoc.RootElement.GetProperty("result").GetProperty("structuredContent").GetProperty("data").GetArrayLength());

            using JsonDocument digestDoc = JsonDocument.Parse(lines[4]);
            Assert.AreEqual(
                "digest_built",
                digestDoc.RootElement.GetProperty("result").GetProperty("structuredContent").GetProperty("verified_observation_code").GetString());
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
    public async Task RunGoalValidatesArgumentsAndHelp()
    {
        using MemoryStream stdin = new();
        using MemoryStream stdout = new();
        using StringWriter stderr = new();

        int helpExit = await CliApplication.RunAsync(["run-goal", "--help"], stdin, stdout, stderr, CancellationToken.None);
        Assert.AreEqual(CliApplication.ExitOk, helpExit);

        int missingGoalExit = await CliApplication.RunAsync(["run-goal"], stdin, stdout, stderr, CancellationToken.None);
        Assert.AreEqual(CliApplication.ExitInvalid, missingGoalExit);
    }
}
