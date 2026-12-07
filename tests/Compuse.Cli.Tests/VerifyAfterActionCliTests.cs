using System.Text;
using Compuse.CuaDriver;

namespace Compuse.Cli.Tests;

[TestClass]
public sealed class VerifyAfterActionCliTests
{
    private static string MissingDriver => Path.Combine(Path.GetTempPath(), "compuse-tests", "missing-cua-driver", "cua-driver.exe");

    [TestMethod]
    public async Task HelpExitsZero()
    {
        (int exit, string stdout, string stderr) = await Run(["verify-after-action", "--help"]);
        Assert.AreEqual(CliApplication.ExitOk, exit);
        StringAssert.Contains(stderr, "Usage:");
        Assert.AreEqual("", stdout);
    }

    [TestMethod]
    public async Task MissingPidAndWindowExitInvalid()
    {
        (int exit, _, string stderr) = await Run(
        [
            "verify-after-action",
            "--action",
            "observe-only",
            "--postcondition",
            "exists",
            "--post-role",
            "Text"
        ]);
        Assert.AreEqual(CliApplication.ExitInvalid, exit);
        StringAssert.Contains(stderr, "--pid and --window are required");
    }

    [TestMethod]
    public async Task MissingActionExitsInvalid()
    {
        (int exit, _, string stderr) = await Run(
        [
            "verify-after-action",
            "--pid",
            "42",
            "--window",
            "0x100",
            "--postcondition",
            "exists",
            "--post-role",
            "Text"
        ]);
        Assert.AreEqual(CliApplication.ExitInvalid, exit);
        StringAssert.Contains(stderr, "--action is required");
    }

    [TestMethod]
    public async Task PostconditionWithoutElementReferenceExitsInvalid()
    {
        (int exit, _, string stderr) = await Run(
        [
            "verify-after-action",
            "--pid",
            "42",
            "--window",
            "0x100",
            "--action",
            "observe-only",
            "--postcondition",
            "exists"
        ]);
        Assert.AreEqual(CliApplication.ExitInvalid, exit);
        StringAssert.Contains(stderr, "postcondition element reference");
    }

    [TestMethod]
    public async Task HotkeyWithSingleKeyExitsInvalid()
    {
        (int exit, _, string stderr) = await Run(
        [
            "verify-after-action",
            "--pid",
            "42",
            "--window",
            "0x100",
            "--action",
            "hotkey",
            "--keys",
            "ctrl",
            "--target-role",
            "Edit",
            "--postcondition",
            "exists",
            "--post-role",
            "Text"
        ]);
        Assert.AreEqual(CliApplication.ExitInvalid, exit);
        StringAssert.Contains(stderr, "--keys requires at least two");
    }

    [TestMethod]
    public async Task UnknownActionExitsInvalid()
    {
        (int exit, _, string stderr) = await Run(
        [
            "verify-after-action",
            "--pid",
            "42",
            "--window",
            "0x100",
            "--action",
            "drag",
            "--postcondition",
            "exists",
            "--post-role",
            "Text"
        ]);
        Assert.AreEqual(CliApplication.ExitInvalid, exit);
        StringAssert.Contains(stderr, "Unknown --action");
    }

    [TestMethod]
    public async Task MissingDriverBinaryIsRefused()
    {
        (int exit, string stdout, string stderr) = await Run(
        [
            "verify-after-action",
            "--pid",
            "42",
            "--window",
            "0x100",
            "--action",
            "observe-only",
            "--postcondition",
            "exists",
            "--post-role",
            "Text",
            "--driver",
            MissingDriver
        ]);
        Assert.AreEqual(CliApplication.ExitRefused, exit);
        StringAssert.Contains(stdout, "outcome=refused");
        StringAssert.Contains(stdout, "code=driver_unavailable");
        StringAssert.Contains(stderr, "not found");
    }

    [TestMethod]
    public async Task ForegroundFlagIsAcceptedByTheParser()
    {
        (int exit, string stdout, _) = await Run(
        [
            "verify-after-action",
            "--pid",
            "42",
            "--window",
            "0x100",
            "--action",
            "observe-only",
            "--postcondition",
            "exists",
            "--post-role",
            "Text",
            "--foreground",
            "--driver",
            MissingDriver
        ]);
        // The parser accepts the command; the missing driver refuses cleanly.
        Assert.AreEqual(CliApplication.ExitRefused, exit);
        StringAssert.Contains(stdout, "code=driver_unavailable");
    }

    // ---------------------------------------------------------------- bounded permissions

    [TestMethod]
    public void DefaultPermissionModeIsBoundedWithoutAManifest()
    {
        DriverConnectionOptions options = VerifyAfterActionCli.BuildDriverOptions("x.exe", manifestPath: null, standardPermissions: false);
        Assert.AreEqual(DriverPermissionMode.Bounded, options.PermissionMode, "The safe bounded path is the default production path.");
        Assert.IsNull(options.CapabilityManifestFile);
    }

    [TestMethod]
    public void ManifestFlagSelectsBoundedModeWithTheManifest()
    {
        DriverConnectionOptions options = VerifyAfterActionCli.BuildDriverOptions("x.exe", manifestPath: "C:\\cap.yaml", standardPermissions: false);
        Assert.AreEqual(DriverPermissionMode.Bounded, options.PermissionMode);
        Assert.AreEqual("C:\\cap.yaml", options.CapabilityManifestFile);
    }

    [TestMethod]
    public void StandardPermissionsRequireTheExplicitOption()
    {
        DriverConnectionOptions options = VerifyAfterActionCli.BuildDriverOptions("x.exe", manifestPath: null, standardPermissions: true);
        Assert.AreEqual(DriverPermissionMode.Standard, options.PermissionMode);
        Assert.IsNull(options.CapabilityManifestFile);
    }

    [TestMethod]
    public async Task StandardAndManifestTogetherAreRejected()
    {
        (int exit, _, string stderr) = await Run(
        [
            "verify-after-action",
            "--pid",
            "42",
            "--window",
            "0x100",
            "--action",
            "observe-only",
            "--postcondition",
            "exists",
            "--post-role",
            "Text",
            "--standard",
            "--manifest",
            "C:\\cap.yaml"
        ]);
        Assert.AreEqual(CliApplication.ExitInvalid, exit);
        StringAssert.Contains(stderr, "mutually exclusive");
    }

    [TestMethod]
    public async Task EffectivePermissionModeIsShownInDiagnostics()
    {
        (int exit, _, string stderr) = await Run(
        [
            "verify-after-action",
            "--pid",
            "42",
            "--window",
            "0x100",
            "--action",
            "observe-only",
            "--postcondition",
            "exists",
            "--post-role",
            "Text",
            "--driver",
            MissingDriver
        ]);
        Assert.AreEqual(CliApplication.ExitRefused, exit);
        StringAssert.Contains(stderr, "permission_mode=bounded", "The effective permission mode must be reported without exposing secrets.");
    }

    [TestMethod]
    public async Task ForegroundSetValueIsRejectedAsInvalidRequest()
    {
        (int exit, _, string stderr) = await Run(
        [
            "verify-after-action",
            "--pid",
            "42",
            "--window",
            "0x100",
            "--action",
            "set-value",
            "--target-role",
            "Edit",
            "--text",
            "x",
            "--postcondition",
            "value-equals",
            "--post-role",
            "Edit",
            "--expect",
            "x",
            "--foreground"
        ]);
        Assert.AreEqual(CliApplication.ExitInvalid, exit);
        StringAssert.Contains(stderr, "foreground is not supported by action SetValue");
    }

    // ---------------------------------------------------------------- identity constraints

    [TestMethod]
    public async Task MutatingActionWithoutIdentityConstraintIsRejected()
    {
        (int exit, _, string stderr) = await Run(
        [
            "verify-after-action",
            "--pid",
            "42",
            "--window",
            "0x100",
            "--action",
            "element-click",
            "--target-role",
            "Button",
            "--postcondition",
            "present",
            "--post-role",
            "Text"
        ]);
        Assert.AreEqual(CliApplication.ExitInvalid, exit);
        StringAssert.Contains(stderr, "--app-name");
    }

    [TestMethod]
    public async Task MutatingActionWithAppNameConstraintIsAcceptedByTheParser()
    {
        // The request parses with an explicit application identity; the missing
        // driver then refuses cleanly, proving the constraint did not block it.
        (int exit, string stdout, _) = await Run(
        [
            "verify-after-action",
            "--pid",
            "42",
            "--window",
            "0x100",
            "--app-name",
            "Calculator",
            "--action",
            "element-click",
            "--target-role",
            "Button",
            "--postcondition",
            "present",
            "--post-role",
            "Text",
            "--driver",
            MissingDriver
        ]);
        Assert.AreEqual(CliApplication.ExitRefused, exit);
        StringAssert.Contains(stdout, "code=driver_unavailable");
    }

    [TestMethod]
    public async Task ObserveOnlyWithoutIdentityConstraintIsAccepted()
    {
        (int exit, string stdout, _) = await Run(
        [
            "verify-after-action",
            "--pid",
            "42",
            "--window",
            "0x100",
            "--action",
            "observe-only",
            "--postcondition",
            "present",
            "--post-role",
            "Text",
            "--driver",
            MissingDriver
        ]);
        Assert.AreEqual(CliApplication.ExitRefused, exit);
        StringAssert.Contains(stdout, "code=driver_unavailable");
    }

    // ---------------------------------------------------------------- index is narrowing-only

    [TestMethod]
    public async Task TargetIndexWithoutStableSelectorIsRejected()
    {
        (int exit, _, string stderr) = await Run(
        [
            "verify-after-action",
            "--pid",
            "42",
            "--window",
            "0x100",
            "--app-name",
            "Calculator",
            "--action",
            "element-click",
            "--target-index",
            "26",
            "--postcondition",
            "present",
            "--post-role",
            "Text"
        ]);
        Assert.AreEqual(CliApplication.ExitInvalid, exit);
        StringAssert.Contains(stderr, "narrowing-only");
    }

    [TestMethod]
    public async Task TargetIndexWithStableSelectorIsAccepted()
    {
        (int exit, string stdout, _) = await Run(
        [
            "verify-after-action",
            "--pid",
            "42",
            "--window",
            "0x100",
            "--app-name",
            "Calculator",
            "--action",
            "element-click",
            "--target-role",
            "Button",
            "--target-index",
            "26",
            "--postcondition",
            "present",
            "--post-role",
            "Text",
            "--driver",
            MissingDriver
        ]);
        Assert.AreEqual(CliApplication.ExitRefused, exit);
        StringAssert.Contains(stdout, "code=driver_unavailable");
    }

    [TestMethod]
    public async Task PostIndexWithoutStableSelectorIsRejected()
    {
        (int exit, _, string stderr) = await Run(
        [
            "verify-after-action",
            "--pid",
            "42",
            "--window",
            "0x100",
            "--app-name",
            "Calculator",
            "--action",
            "observe-only",
            "--postcondition",
            "present",
            "--post-index",
            "8"
        ]);
        Assert.AreEqual(CliApplication.ExitInvalid, exit);
        StringAssert.Contains(stderr, "narrowing-only");
    }

    // ---------------------------------------------------------------- transition postcondition spellings

    [TestMethod]
    public async Task TransitionPostconditionSpellingsAreAccepted()
    {
        foreach (string spelling in new[] { "element-appears", "element-disappears", "window-title-appears", "window-title-disappears" })
        {
            List<string> args =
            [
                "verify-after-action",
                "--pid",
                "42",
                "--window",
                "0x100",
                "--action",
                "observe-only",
                "--postcondition",
                spelling,
                "--expect",
                "History",
                "--driver",
                MissingDriver
            ];
            if (spelling.StartsWith("element", StringComparison.Ordinal))
            {
                args.Insert(args.Count - 2, "--post-role");
                args.Insert(args.Count - 2, "Button");
            }

            (int exit, _, _) = await Run([.. args]);
            Assert.AreEqual(CliApplication.ExitRefused, exit, $"The '{spelling}' postcondition must parse and reach the missing-driver refusal.");
        }
    }

    [TestMethod]
    public async Task PresentAndAbsentSpellingsAreAccepted()
    {
        foreach (string spelling in new[] { "present", "absent" })
        {
            (int exit, _, _) = await Run(
            [
                "verify-after-action",
                "--pid",
                "42",
                "--window",
                "0x100",
                "--action",
                "observe-only",
                "--postcondition",
                spelling,
                "--post-role",
                "Text",
                "--driver",
                MissingDriver
            ]);
            Assert.AreEqual(CliApplication.ExitRefused, exit, $"The '{spelling}' postcondition must parse and reach the missing-driver refusal.");
        }
    }

    private static async Task<(int Exit, string Stdout, string Stderr)> Run(string[] args)
    {
        using MemoryStream input = new();
        using MemoryStream output = new();
        using StringWriter stderr = new();
        int exit = await CliApplication.RunAsync(args, input, output, stderr, CancellationToken.None);
        return (exit, Encoding.UTF8.GetString(output.ToArray()), stderr.ToString());
    }
}
