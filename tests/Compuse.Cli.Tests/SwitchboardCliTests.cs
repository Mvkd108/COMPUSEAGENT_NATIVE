using System.Text;

namespace Compuse.Cli.Tests;

[TestClass]
public sealed class SwitchboardCliTests
{
    [TestMethod]
    public async Task SwitchboardRefusesWhenNotExplicitlyEnabled()
    {
        using MemoryStream stdin = new();
        using MemoryStream stdout = new();
        using StringWriter stderr = new();

        int exit = await CliApplication.RunAsync(["switchboard"], stdin, stdout, stderr, CancellationToken.None);

        Assert.AreEqual(CliApplication.ExitRefused, exit);
        Assert.IsTrue(stderr.ToString().Contains("off by default", StringComparison.OrdinalIgnoreCase));
    }

    [TestMethod]
    public async Task SwitchboardPausedReturnsZeroSessions()
    {
        using MemoryStream stdin = new();
        using MemoryStream stdout = new();
        using StringWriter stderr = new();

        int exit = await CliApplication.RunAsync(["switchboard", "--enable", "--pause"], stdin, stdout, stderr, CancellationToken.None);

        Assert.AreEqual(CliApplication.ExitOk, exit);
        string output = Encoding.UTF8.GetString(stdout.ToArray());
        Assert.IsTrue(output.Contains("observer_status=paused", StringComparison.Ordinal));
        Assert.IsTrue(output.Contains("sessions=0", StringComparison.Ordinal));
    }
}
