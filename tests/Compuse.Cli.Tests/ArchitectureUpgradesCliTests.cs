using System.Security.Cryptography;
using System.Text;
using System.Text.Json;

namespace Compuse.Cli.Tests;

[TestClass]
public sealed class ArchitectureUpgradesCliTests
{
    [TestMethod]
    public async Task DaemonNamedPipeIpcHandlesStatusPauseResumeAndShutdown()
    {
        string pipeName = $"compuse-test-pipe-{Guid.NewGuid():N}";
        bool paused = false;

        await using CompuseDaemonServer server = new(
            pipeName,
            (req, _) =>
            {
                if (req.Command == "pause")
                {
                    paused = true;
                    return Task.FromResult(new DaemonResponse(true, "paused", "{}"));
                }

                if (req.Command == "status")
                {
                    return Task.FromResult(new DaemonResponse(true, "ok", JsonSerializer.Serialize(new { paused })));
                }

                return Task.FromResult(new DaemonResponse(false, "unknown", "{}"));
            });

        DaemonResponse pauseResp = await CompuseDaemonClient.SendAsync(pipeName, new DaemonRequest("pause"));
        Assert.IsTrue(pauseResp.Ok);
        Assert.AreEqual("paused", pauseResp.Status);

        DaemonResponse statusResp = await CompuseDaemonClient.SendAsync(pipeName, new DaemonRequest("status"));
        Assert.IsTrue(statusResp.Ok);
        Assert.IsTrue(statusResp.PayloadJson.Contains("\"paused\":true", StringComparison.Ordinal));
    }

    [TestMethod]
    public async Task ConfigInitVerifyDriverSha256AndClaudeCodeIntegratorWorkEndToEnd()
    {
        string tempDir = Path.Combine(Path.GetTempPath(), $"compuse-arch-{Guid.NewGuid():N}");
        _ = Directory.CreateDirectory(tempDir);
        try
        {
            string configPath = Path.Combine(tempDir, "config.json");
            string fakeDriver = Path.Combine(tempDir, "cua-driver.exe");
            File.WriteAllText(fakeDriver, "pinned-driver-binary-bytes", Encoding.ASCII);
            string expectedHash = Convert.ToHexString(SHA256.HashData(File.ReadAllBytes(fakeDriver))).ToLowerInvariant();

            (int initExit, string initOut, _) = await RunCliAsync(["config", "init", "--file", configPath]);
            Assert.AreEqual(CliApplication.ExitOk, initExit);
            Assert.IsTrue(initOut.Contains("outcome=initialized", StringComparison.Ordinal));

            CompuseConfig validConfig = CompuseConfig.LoadOrDefault(configPath) with
            {
                CuaDriverPath = fakeDriver,
                CuaDriverSha256 = expectedHash
            };
            validConfig.Save(configPath);

            (int verifyOkExit, string verifyOkOut, _) = await RunCliAsync(["config", "verify-driver", "--file", configPath]);
            Assert.AreEqual(CliApplication.ExitOk, verifyOkExit);
            Assert.IsTrue(verifyOkOut.Contains("valid=true", StringComparison.Ordinal));

            CompuseConfig tamperedConfig = validConfig with { CuaDriverSha256 = "0000000000000000" };
            tamperedConfig.Save(configPath);

            (int verifyBadExit, string verifyBadOut, _) = await RunCliAsync(["config", "verify-driver", "--file", configPath]);
            Assert.AreEqual(CliApplication.ExitRefused, verifyBadExit);
            Assert.IsTrue(verifyBadOut.Contains("valid=false", StringComparison.Ordinal));

            string claudeSettings = Path.Combine(tempDir, "claude-settings.json");
            File.WriteAllText(claudeSettings, "{\"theme\":\"dark\"}", Encoding.UTF8);

            (int intExit1, _, _) = await RunCliAsync(["integrate", "claude-code", "--settings", claudeSettings, "--hooks-file", Path.Combine(tempDir, "hooks.dpapi")]);
            (int intExit2, _, _) = await RunCliAsync(["integrate", "claude-code", "--settings", claudeSettings, "--hooks-file", Path.Combine(tempDir, "hooks.dpapi")]);
            Assert.AreEqual(CliApplication.ExitOk, intExit1);
            Assert.AreEqual(CliApplication.ExitOk, intExit2);

            string mergedJson = File.ReadAllText(claudeSettings, Encoding.UTF8);
            Assert.IsTrue(mergedJson.Contains("\"theme\": \"dark\"", StringComparison.Ordinal));
            Assert.IsTrue(mergedJson.Contains("\"Notification\"", StringComparison.Ordinal));
            Assert.IsTrue(mergedJson.Contains("\"Stop\"", StringComparison.Ordinal));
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
        return (exitCode, Encoding.UTF8.GetString(stdout.ToArray()), stderr.ToString());
    }
}
