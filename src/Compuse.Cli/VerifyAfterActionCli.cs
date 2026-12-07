using System.Globalization;
using System.Text;
using Compuse.Contracts;
using Compuse.CuaDriver;
using Compuse.Runtime;
using Compuse.VerifyAfterAction;

namespace Compuse.Cli;

/// <summary>
/// The <c>verify-after-action</c> CLI command: execute one Windows action
/// through the Cua Driver adapter, then independently observe the application-
/// owned state and return <c>committed</c> only when the requested state is
/// proven. Exit codes follow the product convention (0 committed, 1 invalid
/// request, 2 refused, 3 failed, 4 indeterminate).
/// </summary>
internal static class VerifyAfterActionCli
{
    internal static async Task<int> RunAsync(
        IReadOnlyList<string> args,
        Stream stdout,
        TextWriter stderr,
        CancellationToken cancellationToken)
    {
        Parsed parsed = Parse(args);
        if (parsed.ShowHelp)
        {
            stderr.Write(HelpText());
            return CliApplication.ExitOk;
        }

        if (parsed.Error is not null)
        {
            stderr.WriteLine(parsed.Error);
            stderr.Write(HelpText());
            return CliApplication.ExitInvalid;
        }

        string? driverExe = parsed.DriverPath
            ?? Environment.GetEnvironmentVariable("COMPUSE_CUA_DRIVER_EXE");
        if (string.IsNullOrWhiteSpace(driverExe))
        {
            stderr.WriteLine("A Cua Driver executable is required. Pass --driver <path> or set COMPUSE_CUA_DRIVER_EXE.");
            return CliApplication.ExitInvalid;
        }

        await using WindowsComputerDriver driver = new(BuildDriverOptions(driverExe, parsed.ManifestPath, parsed.StandardPermissions));
        await using OperationRuntime runtime = new(new SystemOperationClock());
        runtime.Register(new VerifyAfterActionHandler(driver));
        stderr.WriteLine($"permission_mode={driver.EffectivePermissionMode}");

        VerifyAfterActionRequest request = parsed.Request!;
        OperationResult result;
        try
        {
            result = await runtime.RunAsync(
                request,
                request.CorrelationId,
                parsed.DeadlineUtc,
                cancellationToken);
        }
        catch (OperationCanceledException)
        {
            result = OperationResult.Refused(
                request.CorrelationId,
                new RefusalInfo(VerifyAfterActionCode.Cancelled, "The operation was cancelled."));
        }

        WriteResult(stdout, stderr, result);
        return result.Outcome switch
        {
            OperationOutcome.Committed => CliApplication.ExitOk,
            OperationOutcome.Refused => CliApplication.ExitRefused,
            OperationOutcome.Failed => CliApplication.ExitFailed,
            OperationOutcome.Indeterminate => CliApplication.ExitIndeterminate,
            _ => CliApplication.ExitFailed
        };
    }

    private static Parsed Parse(IReadOnlyList<string> args)
    {
        ArgumentNullException.ThrowIfNull(args);
        List<string> tokens = [.. args];
        if (tokens.Count > 0 && string.Equals(tokens[0], "verify-after-action", StringComparison.OrdinalIgnoreCase))
        {
            tokens.RemoveAt(0);
        }

        bool help = tokens.Count > 0 && tokens.Any(static token => token is "-h" or "--help");
        if (help || tokens.Count == 0)
        {
            return new Parsed(showHelp: true);
        }

        uint? pid = null;
        ulong? windowId = null;
        string? action = null;
        string? targetRole = null;
        string? targetName = null;
        string? targetLabel = null;
        int? targetIndex = null;
        int? x = null;
        int? y = null;
        string? text = null;
        string? key = null;
        List<string> keys = [];
        string? direction = null;
        string? by = null;
        int? amount = null;
        string? postcondition = null;
        string? expect = null;
        string? postRole = null;
        string? postName = null;
        string? postLabel = null;
        int? postIndex = null;
        string? appName = null;
        string? appTitle = null;
        bool foreground = false;
        int? timeoutSeconds = null;
        string? correlation = null;
        string? driverPath = null;
        string? manifestPath = null;
        bool standardPermissions = false;

        for (int index = 0; index < tokens.Count; index++)
        {
            string token = tokens[index];
            string? value = index + 1 < tokens.Count ? tokens[index + 1] : null;
            switch (token)
            {
                case "--pid":
                    if (!uint.TryParse(Next(tokens, ref index, "--pid"), NumberStyles.None, CultureInfo.InvariantCulture, out uint pidValue) || pidValue == 0)
                    {
                        return Error("--pid must be a nonzero unsigned integer process id.");
                    }

                    pid = pidValue;
                    break;
                case "--window":
                case "--hwnd":
                    string raw = Next(tokens, ref index, token) ?? string.Empty;
                    string digits = raw;
                    NumberStyles styles = NumberStyles.Integer;
                    if (raw.StartsWith("0x", StringComparison.OrdinalIgnoreCase))
                    {
                        digits = raw[2..];
                        styles = NumberStyles.HexNumber;
                    }

                    if (!ulong.TryParse(digits, styles, CultureInfo.InvariantCulture, out ulong windowValue) || windowValue == 0)
                    {
                        return Error("--window must be a nonzero unsigned integer window handle.");
                    }

                    windowId = windowValue;
                    break;
                case "--action":
                    action = Next(tokens, ref index, "--action");
                    break;
                case "--target-role":
                    targetRole = Next(tokens, ref index, "--target-role");
                    break;
                case "--target-name":
                    targetName = Next(tokens, ref index, "--target-name");
                    break;
                case "--target-label":
                    targetLabel = Next(tokens, ref index, "--target-label");
                    break;
                case "--target-index":
                    if (!int.TryParse(Next(tokens, ref index, "--target-index"), NumberStyles.None, CultureInfo.InvariantCulture, out int targetIndexValue) || targetIndexValue < 0)
                    {
                        return Error("--target-index must be a non-negative integer element index.");
                    }

                    targetIndex = targetIndexValue;
                    break;
                case "--x":
                    if (!int.TryParse(Next(tokens, ref index, "--x"), NumberStyles.Integer, CultureInfo.InvariantCulture, out int xValue))
                    {
                        return Error("--x must be an integer window-local pixel coordinate.");
                    }

                    x = xValue;
                    break;
                case "--y":
                    if (!int.TryParse(Next(tokens, ref index, "--y"), NumberStyles.Integer, CultureInfo.InvariantCulture, out int yValue))
                    {
                        return Error("--y must be an integer window-local pixel coordinate.");
                    }

                    y = yValue;
                    break;
                case "--text":
                    text = Next(tokens, ref index, "--text");
                    break;
                case "--key":
                    key = Next(tokens, ref index, "--key");
                    break;
                case "--keys":
                    keys = (Next(tokens, ref index, "--keys") ?? string.Empty)
                        .Split(',', StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries)
                        .ToList();
                    break;
                case "--direction":
                    direction = Next(tokens, ref index, "--direction");
                    break;
                case "--by":
                    by = Next(tokens, ref index, "--by");
                    break;
                case "--amount":
                    if (!int.TryParse(Next(tokens, ref index, "--amount"), NumberStyles.None, CultureInfo.InvariantCulture, out int amountValue) || amountValue < 1)
                    {
                        return Error("--amount must be a positive integer.");
                    }

                    amount = amountValue;
                    break;
                case "--postcondition":
                    postcondition = Next(tokens, ref index, "--postcondition");
                    break;
                case "--expect":
                    expect = Next(tokens, ref index, "--expect");
                    break;
                case "--post-role":
                    postRole = Next(tokens, ref index, "--post-role");
                    break;
                case "--post-name":
                    postName = Next(tokens, ref index, "--post-name");
                    break;
                case "--post-label":
                    postLabel = Next(tokens, ref index, "--post-label");
                    break;
                case "--post-index":
                    if (!int.TryParse(Next(tokens, ref index, "--post-index"), NumberStyles.None, CultureInfo.InvariantCulture, out int postIndexValue) || postIndexValue < 0)
                    {
                        return Error("--post-index must be a non-negative integer element index.");
                    }

                    postIndex = postIndexValue;
                    break;
                case "--app-name":
                    appName = Next(tokens, ref index, "--app-name");
                    break;
                case "--app-title":
                    appTitle = Next(tokens, ref index, "--app-title");
                    break;
                case "--foreground":
                    foreground = true;
                    break;
                case "--background":
                    foreground = false;
                    break;
                case "--timeout":
                    if (!int.TryParse(Next(tokens, ref index, "--timeout"), NumberStyles.None, CultureInfo.InvariantCulture, out int seconds)
                        || seconds < 1
                        || seconds > 86400)
                    {
                        return Error("--timeout must be an integer number of seconds between 1 and 86400.");
                    }

                    timeoutSeconds = seconds;
                    break;
                case "--correlation":
                    correlation = Next(tokens, ref index, "--correlation");
                    break;
                case "--driver":
                    driverPath = Next(tokens, ref index, "--driver");
                    break;
                case "--manifest":
                    manifestPath = Next(tokens, ref index, "--manifest");
                    break;
                case "--standard":
                    standardPermissions = true;
                    break;
                default:
                    if (token.StartsWith('-'))
                    {
                        return Error($"Unknown argument '{token}'.");
                    }

                    return Error($"Unexpected value '{token}'.");
            }
        }

        DateTimeOffset? deadlineUtc = timeoutSeconds is int timeout
            ? DateTimeOffset.UtcNow.AddSeconds(timeout)
            : null;

        if (pid is null || windowId is null)
        {
            return Error("--pid and --window are required.");
        }

        if (standardPermissions && manifestPath is not null)
        {
            return Error("--standard and --manifest are mutually exclusive; standard mode never carries a capability manifest.");
        }

        try
        {
            CorrelationId correlationId = correlation is null ? CorrelationId.New() : CorrelationId.Parse(correlation);
            VerifyAfterActionSpec actionSpec = BuildAction(action, targetRole, targetName, targetLabel, targetIndex, x, y, text, key, keys, direction, by, amount);
            VerifyAfterPostcondition post = BuildPostcondition(postcondition, expect, postRole, postName, postLabel, postIndex);
            WindowIdentityHint? identityHint = BuildIdentityHint(appName, appTitle);
            VerifyAfterActionRequest request = new(
                correlationId,
                pid.Value,
                windowId.Value,
                actionSpec,
                post,
                deadlineUtc,
                foreground ? DriverDeliveryMode.Foreground : DriverDeliveryMode.Background,
                identityHint);
            if (actionSpec.Kind != VerifyAfterActionKind.ObserveOnly && identityHint is null)
            {
                return Error("Mutating verify-after-action requests require an application identity constraint: pass --app-name <name> or --app-title <substring> so the target window is never addressed by raw PID and HWND alone.");
            }

            return new Parsed(showHelp: false, error: null, request, deadlineUtc, driverPath, manifestPath, standardPermissions);
        }
        catch (Exception ex) when (ex is ArgumentException or FormatException or NotSupportedException)
        {
            return Error(ex.Message);
        }
    }

    private static string? Next(List<string> tokens, ref int index, string name)
    {
        if (index + 1 >= tokens.Count)
        {
            throw new ArgumentException($"Missing value for {name}.");
        }

        return tokens[++index];
    }

    /// <summary>
    /// Builds the driver connection options for <c>verify-after-action</c>. The
    /// safe bounded capability-manifest path is the default; broader standard
    /// permissions require the explicit <c>--standard</c> option and are never
    /// selected implicitly. Ambient <c>CUA_DRIVER_*</c> permission variables are
    /// never read, so they cannot change the effective policy.
    /// </summary>
    internal static DriverConnectionOptions BuildDriverOptions(string driverPath, string? manifestPath, bool standardPermissions)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(driverPath);
        DriverConnectionOptions options = new(driverPath);
        if (standardPermissions)
        {
            options.PermissionMode = DriverPermissionMode.Standard;
            return options;
        }

        options.PermissionMode = DriverPermissionMode.Bounded;
        options.CapabilityManifestFile = manifestPath;
        return options;
    }

    private static VerifyAfterActionSpec BuildAction(
        string? action,
        string? targetRole,
        string? targetName,
        string? targetLabel,
        int? targetIndex,
        int? x,
        int? y,
        string? text,
        string? key,
        List<string> keys,
        string? direction,
        string? by,
        int? amount)
    {
        ElementReference? target = BuildReference(targetRole, targetName, targetLabel, targetIndex, requireAny: false);
        switch (action)
        {
            case "element-click":
                return VerifyAfterActionSpec.ElementClick(RequiredTarget(target));
            case "coordinate-click":
                return VerifyAfterActionSpec.CoordinateClick(x ?? throw new ArgumentException("--x is required for coordinate-click."), y ?? throw new ArgumentException("--y is required for coordinate-click."));
            case "set-value":
                return VerifyAfterActionSpec.SetValue(RequiredTarget(target), text ?? throw new ArgumentException("--text is required for set-value."));
            case "type-text":
                return VerifyAfterActionSpec.TypeText(RequiredTarget(target), text ?? throw new ArgumentException("--text is required for type-text."));
            case "press-key":
                return VerifyAfterActionSpec.PressKey(RequiredTarget(target), key ?? throw new ArgumentException("--key is required for press-key."));
            case "hotkey":
                return VerifyAfterActionSpec.Hotkey(RequiredTarget(target), keys.Count >= 2 ? keys : throw new ArgumentException("--keys requires at least two comma-separated keys."));
            case "scroll":
                ScrollDirection scrollDirection = direction switch
                {
                    "up" => ScrollDirection.Up,
                    "down" => ScrollDirection.Down,
                    "left" => ScrollDirection.Left,
                    "right" => ScrollDirection.Right,
                    _ => throw new ArgumentException("--direction must be up, down, left, or right.")
                };
                ScrollStep scrollStep = (by ?? "line") switch
                {
                    "line" => ScrollStep.Line,
                    "page" => ScrollStep.Page,
                    _ => throw new ArgumentException("--by must be line or page.")
                };
                return VerifyAfterActionSpec.Scroll(scrollDirection, scrollStep, amount ?? 1);
            case "observe-only":
                return VerifyAfterActionSpec.ObserveOnly();
            case null:
                throw new ArgumentException("--action is required.");
            default:
                throw new ArgumentException($"Unknown --action '{action}'.");
        }
    }

    private static VerifyAfterPostcondition BuildPostcondition(
        string? kind,
        string? expect,
        string? postRole,
        string? postName,
        string? postLabel,
        int? postIndex)
    {
        switch (kind)
        {
            case "window-absent":
                return VerifyAfterPostcondition.WindowAbsent();
            case "window-title-appears":
                return VerifyAfterPostcondition.WindowTitleAppears(expect ?? throw new ArgumentException("--expect is required for window-title-appears."));
            case "window-title-disappears":
                return VerifyAfterPostcondition.WindowTitleDisappears(expect ?? throw new ArgumentException("--expect is required for window-title-disappears."));
        }

        ElementReference reference = BuildReference(postRole, postName, postLabel, postIndex, requireAny: true)!;
        switch (kind)
        {
            case "value-equals":
                return VerifyAfterPostcondition.ValueEquals(expect ?? throw new ArgumentException("--expect is required for value-equals."), reference);
            case "label-contains":
                return VerifyAfterPostcondition.LabelContains(expect ?? throw new ArgumentException("--expect is required for label-contains."), reference);
            case "exists":
            case "present":
                return VerifyAfterPostcondition.Present(reference);
            case "absent":
                return VerifyAfterPostcondition.Absent(reference);
            case "element-appears":
                return VerifyAfterPostcondition.ElementAppears(reference);
            case "element-disappears":
                return VerifyAfterPostcondition.ElementDisappears(reference);
            case "enabled":
                return VerifyAfterPostcondition.Enabled(ParseBool(expect, "enabled"), reference);
            case "selected":
                return VerifyAfterPostcondition.Selected(ParseBool(expect, "selected"), reference);
            case null:
                throw new ArgumentException("--postcondition is required.");
            default:
                throw new ArgumentException($"Unknown --postcondition '{kind}'.");
        }
    }

    private static ElementReference? BuildReference(
        string? role,
        string? nameContains,
        string? labelEquals,
        int? index,
        bool requireAny)
    {
        if (string.IsNullOrWhiteSpace(role)
            && string.IsNullOrWhiteSpace(nameContains)
            && string.IsNullOrWhiteSpace(labelEquals)
            && index is null)
        {
            if (requireAny)
            {
                throw new ArgumentException("A postcondition element reference requires --post-role, --post-name, --post-label, or --post-index with one of those.");
            }

            return null;
        }

        if (index is not null
            && string.IsNullOrWhiteSpace(role)
            && string.IsNullOrWhiteSpace(nameContains)
            && string.IsNullOrWhiteSpace(labelEquals))
        {
            throw new ArgumentException("An element index is narrowing-only and must be accompanied by --target-role/--post-role, --target-name/--post-name, or --target-label/--post-label.");
        }

        return new ElementReference(role, nameContains, labelEquals, index: index);
    }

    private static WindowIdentityHint? BuildIdentityHint(string? appName, string? appTitle)
    {
        if (appName is null && appTitle is null)
        {
            return null;
        }

        return new WindowIdentityHint(appName: appName, titleContains: appTitle);
    }

    private static ElementReference RequiredTarget(ElementReference? reference) =>
        reference ?? throw new ArgumentException("An element action requires --target-role, --target-name, --target-label, or --target-index with one of those.");

    private static bool ParseBool(string? value, string name)
    {
        if (bool.TryParse(value, out bool parsed))
        {
            return parsed;
        }

        throw new ArgumentException($"--expect must be true or false for {name}.");
    }

    private static Parsed Error(string message) => new(showHelp: false, error: message);

    private static void WriteResult(Stream stdout, TextWriter stderr, OperationResult result)
    {
        StreamWriter writer = new(stdout, new UTF8Encoding(encoderShouldEmitUTF8Identifier: false), leaveOpen: true);
        writer.WriteLine($"outcome={result.Outcome.ToString().ToLowerInvariant()}");
        writer.WriteLine($"correlation={result.CorrelationId}");
        if (result.Refusal is not null)
        {
            writer.WriteLine($"code={result.Refusal.Code}");
            stderr.WriteLine(result.Refusal.Message);
        }
        else if (result.Failure is not null)
        {
            writer.WriteLine($"code={result.Failure.Code}");
            stderr.WriteLine(result.Failure.Message);
        }

        for (int index = 0; index < result.Evidence.Count; index++)
        {
            VerificationEvidence item = result.Evidence[index];
            writer.WriteLine($"evidence={KindToken(item.Kind)}:{item.Code}");
            if (item.ArtifactReference is not null)
            {
                writer.WriteLine($"artifact={item.ArtifactReference}");
            }
        }

        writer.Flush();
    }

    private static string KindToken(VerificationEvidenceKind kind) =>
        kind switch
        {
            VerificationEvidenceKind.OsApiReturn => "os_api_return",
            VerificationEvidenceKind.ExternalSideEffectObservation => "external_side_effect_observation",
            VerificationEvidenceKind.DiagnosticArtifact => "diagnostic_artifact",
            _ => "unknown"
        };

    internal static string HelpText() =>
        """
        Usage:
          compuse verify-after-action --pid <pid> --window <hwnd> --app-name <name>|--app-title <substring>
            --action <element-click|coordinate-click|set-value|type-text|press-key|hotkey|scroll|observe-only>
            [--target-role <role>] [--target-name <substring>] [--target-label <exact label>] [--target-index <n>]
            [--x <x> --y <y>] [--text <text>] [--key <key>] [--keys <k1,k2>]
            [--direction <up|down|left|right>] [--by <line|page>] [--amount <n>]
            --postcondition <value-equals|label-contains|exists|present|absent|element-appears|element-disappears|enabled|selected|window-absent|window-title-appears|window-title-disappears>
            [--post-role <role>] [--post-name <substring>] [--post-label <exact label>] [--post-index <n>] [--expect <value>]
            [--background|--foreground] [--timeout <seconds>] [--correlation <guid>]
            [--driver <path>] [--manifest <capability.yaml>|--standard]

        Executes one Windows action through the Cua Driver adapter, then reads back
        the application-owned state and returns committed only when the requested
        state is proven by an independent observation. Background delivery is the
        default; foreground is explicit and never a silent fallback.
        Mutating actions require --app-name or --app-title so a window is never
        addressed by raw PID and HWND alone. An element index (--target-index /
        --post-index) is narrowing-only and must accompany a stable selector.
        Coordinate clicks are window-local screenshot pixels validated against the
        captured screenshot dimensions.
        The driver executable is read from --driver or COMPUSE_CUA_DRIVER_EXE.
        The safe bounded capability-manifest mode is the default; it fails closed
        without --manifest. --standard explicitly selects the broader standard
        permission set and is never implied. Ambient CUA_DRIVER_* permission
        variables never change the effective policy.
        """ + Environment.NewLine;

    private sealed class Parsed
    {
        internal Parsed(
            bool showHelp,
            string? error = null,
            VerifyAfterActionRequest? request = null,
            DateTimeOffset? deadlineUtc = null,
            string? driverPath = null,
            string? manifestPath = null,
            bool standardPermissions = false)
        {
            ShowHelp = showHelp;
            Error = error;
            Request = request;
            DeadlineUtc = deadlineUtc;
            DriverPath = driverPath;
            ManifestPath = manifestPath;
            StandardPermissions = standardPermissions;
        }

        internal bool ShowHelp { get; }

        internal string? Error { get; }

        internal VerifyAfterActionRequest? Request { get; }

        internal DateTimeOffset? DeadlineUtc { get; }

        internal string? DriverPath { get; }

        internal string? ManifestPath { get; }

        internal bool StandardPermissions { get; }
    }
}
