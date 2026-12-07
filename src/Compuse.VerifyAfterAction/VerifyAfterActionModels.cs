using Compuse.Contracts;
using Compuse.CuaDriver;

namespace Compuse.VerifyAfterAction;

/// <summary>
/// The single action a <c>verify_after_action</c> request performs. It is a
/// narrow, closed vocabulary; every kind is one dispatch through the Cua Driver
/// adapter. Foreground delivery is never implied by the request.
/// </summary>
public enum VerifyAfterActionKind
{
    ElementClick = 1,
    CoordinateClick = 2,
    SetValue = 3,
    TypeText = 4,
    PressKey = 5,
    Hotkey = 6,
    Scroll = 7,
    ObserveOnly = 8,
}

/// <summary>
/// A stable reference to an element inside a window snapshot, matched by role,
/// label, and/or automation id. Matching is deterministic: a reference that
/// resolves to more than one element is ambiguous and is refused before any
/// dispatch. The handler resolves it to a fresh element token from its own
/// snapshot, so callers never hold a pre-captured token that a new snapshot
/// would invalidate.
/// </summary>
public sealed record ElementReference
{
    public ElementReference(
        string? role = null,
        string? nameContains = null,
        string? labelEquals = null,
        string? automationId = null,
        int? index = null)
    {
        if (nameContains is not null && labelEquals is not null)
        {
            throw new ArgumentException(
                "An element reference cannot combine a name-contains substring with an exact label.",
                nameof(labelEquals));
        }

        if (nameContains is not null && automationId is not null)
        {
            throw new ArgumentException(
                "An element reference cannot combine a name-contains substring with an automation id.",
                nameof(automationId));
        }

        if (labelEquals is not null && automationId is not null)
        {
            throw new ArgumentException(
                "An element reference cannot combine an exact label with an automation id.",
                nameof(automationId));
        }

        if (string.IsNullOrWhiteSpace(role)
            && string.IsNullOrWhiteSpace(nameContains)
            && string.IsNullOrWhiteSpace(labelEquals)
            && string.IsNullOrWhiteSpace(automationId)
            && index is null)
        {
            throw new ArgumentException(
                "An element reference requires a role, a name-contains label substring, an exact label, an automation id, or an explicit index combined with one of those.",
                nameof(role));
        }

        if (role is not null && string.IsNullOrWhiteSpace(role))
        {
            throw new ArgumentException("An element reference role cannot be blank.", nameof(role));
        }

        if (nameContains is not null && string.IsNullOrWhiteSpace(nameContains))
        {
            throw new ArgumentException("An element reference name-contains cannot be blank.", nameof(nameContains));
        }

        if (labelEquals is not null && string.IsNullOrWhiteSpace(labelEquals))
        {
            throw new ArgumentException("An element reference exact label cannot be blank.", nameof(labelEquals));
        }

        if (automationId is not null && string.IsNullOrWhiteSpace(automationId))
        {
            throw new ArgumentException("An element reference automation id cannot be blank.", nameof(automationId));
        }

        if (index is < 0)
        {
            throw new ArgumentOutOfRangeException(nameof(index), index, "An element reference index cannot be negative.");
        }

        if (index is not null
            && string.IsNullOrWhiteSpace(role)
            && string.IsNullOrWhiteSpace(nameContains)
            && string.IsNullOrWhiteSpace(labelEquals)
            && string.IsNullOrWhiteSpace(automationId))
        {
            // A snapshot index is not a stable selector by itself; a stale index
            // in a refreshed snapshot could silently name a different element.
            // An index is only a narrowing refinement of a durable constraint.
            throw new ArgumentException(
                "An element reference index is narrowing-only and must be combined with a role, a label, or an automation id.",
                nameof(index));
        }

        Role = role;
        NameContains = nameContains;
        LabelEquals = labelEquals;
        AutomationId = automationId;
        Index = index;
    }

    public string? Role { get; }

    public string? NameContains { get; }

    public string? LabelEquals { get; }

    public string? AutomationId { get; }

    public int? Index { get; }

    /// <summary>
    /// Determines whether a snapshot element satisfies every constraint in this
    /// reference. All constraints are conjunctive; an explicit index must point
    /// at an element that also satisfies the other constraints, never at an
    /// arbitrary element.
    /// </summary>
    public bool Matches(AccessibilityElementInfo element)
    {
        ArgumentNullException.ThrowIfNull(element);

        if (Index is int index && element.ElementIndex != index)
        {
            return false;
        }

        if (Role is not null && !string.Equals(element.Role, Role, StringComparison.OrdinalIgnoreCase))
        {
            return false;
        }

        if (NameContains is not null
            && (element.Label is null
                || !element.Label.Contains(NameContains, StringComparison.OrdinalIgnoreCase)))
        {
            return false;
        }

        if (LabelEquals is not null
            && !string.Equals(element.Label, LabelEquals, StringComparison.OrdinalIgnoreCase))
        {
            return false;
        }

        if (AutomationId is not null
            && !string.Equals(element.AutomationId, AutomationId, StringComparison.OrdinalIgnoreCase))
        {
            return false;
        }

        return true;
    }
}

/// <summary>
/// The outcome of resolving an <see cref="ElementReference"/> against a window
/// snapshot. Exactly one of <c>Found</c>, <c>NotFound</c>, or <c>Ambiguous</c> is
/// produced when the snapshot is complete; <c>Incomplete</c> means the snapshot
/// was truncated or otherwise too incomplete to draw a definitive conclusion.
/// </summary>
public enum ElementResolutionKind
{
    Found = 1,
    NotFound = 2,
    Ambiguous = 3,
    Incomplete = 4,
}

public sealed record ElementResolution
{
    private ElementResolution(
        ElementResolutionKind kind,
        AccessibilityElementInfo? element,
        int matchCount,
        string? reason)
    {
        if (kind == default || !Enum.IsDefined(kind))
        {
            throw new ArgumentOutOfRangeException(nameof(kind), kind, "An element resolution kind must be defined.");
        }

        if (kind == ElementResolutionKind.Found && element is null)
        {
            throw new ArgumentException("A found resolution requires the matched element.", nameof(element));
        }

        Kind = kind;
        Element = element;
        MatchCount = matchCount;
        Reason = reason;
    }

    public ElementResolutionKind Kind { get; }

    public AccessibilityElementInfo? Element { get; }

    public int MatchCount { get; }

    public string? Reason { get; }

    public static ElementResolution Found(AccessibilityElementInfo element) =>
        new(ElementResolutionKind.Found, element, matchCount: 1, reason: null);

    public static ElementResolution NotFound() =>
        new(ElementResolutionKind.NotFound, element: null, matchCount: 0, reason: null);

    public static ElementResolution Ambiguous(int count) =>
        new(ElementResolutionKind.Ambiguous, element: null, matchCount: count, reason: null);

    public static ElementResolution Incomplete(string reason)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(reason);
        return new ElementResolution(ElementResolutionKind.Incomplete, element: null, matchCount: 0, reason);
    }
}

/// <summary>
/// The application-owned postcondition to prove after the action. The handler
/// re-reads the referenced element from a fresh snapshot after dispatch and
/// evaluates exactly one condition against it. Proof of the requested state is
/// product-owned independent observation, never the action's success return.
/// </summary>
/// <remarks>
/// Desired-state conditions (<see cref="Present"/>, <see cref="Absent"/>) assert
/// a final state and may start in either state. Transition conditions
/// (<see cref="ElementAppears"/>, <see cref="ElementDisappears"/>,
/// <see cref="WindowAbsent"/>, <see cref="WindowTitleAppears"/>,
/// <see cref="WindowTitleDisappears"/>) require a proven baseline-to-final
/// change: the pre-action baseline must contradict the transition, and the
/// transition is proven only after the changed state is observed stably.
/// </remarks>
public enum VerifyAfterPostconditionKind
{
    ValueEquals = 1,
    LabelContains = 2,
    Present = 3,
    Absent = 4,
    Enabled = 5,
    Selected = 6,
    ElementAppears = 7,
    ElementDisappears = 8,
    WindowAbsent = 9,
    WindowTitleAppears = 10,
    WindowTitleDisappears = 11,
}

public sealed record VerifyAfterPostcondition
{
    private VerifyAfterPostcondition(
        VerifyAfterPostconditionKind kind,
        string? expectedText,
        bool? expectedBool,
        ElementReference? reference)
    {
        if (kind == default || !Enum.IsDefined(kind))
        {
            throw new ArgumentOutOfRangeException(nameof(kind), kind, "A postcondition kind must be defined.");
        }

        switch (kind)
        {
            case VerifyAfterPostconditionKind.ValueEquals:
            case VerifyAfterPostconditionKind.LabelContains:
                if (expectedText is null)
                {
                    throw new ArgumentException("A value/label postcondition requires an expected text.", nameof(expectedText));
                }

                if (reference is null)
                {
                    throw new ArgumentException("A value/label postcondition requires an element reference.", nameof(reference));
                }

                break;
            case VerifyAfterPostconditionKind.Present:
            case VerifyAfterPostconditionKind.Absent:
            case VerifyAfterPostconditionKind.ElementAppears:
            case VerifyAfterPostconditionKind.ElementDisappears:
                if (reference is null)
                {
                    throw new ArgumentException("A presence/absence postcondition requires an element reference.", nameof(reference));
                }

                break;
            case VerifyAfterPostconditionKind.Enabled:
            case VerifyAfterPostconditionKind.Selected:
                if (expectedBool is null)
                {
                    throw new ArgumentException("An enabled/selected postcondition requires an expected boolean.", nameof(expectedBool));
                }

                if (reference is null)
                {
                    throw new ArgumentException("An enabled/selected postcondition requires an element reference.", nameof(reference));
                }

                break;
            case VerifyAfterPostconditionKind.WindowAbsent:
                break;
            case VerifyAfterPostconditionKind.WindowTitleAppears:
            case VerifyAfterPostconditionKind.WindowTitleDisappears:
                if (string.IsNullOrWhiteSpace(expectedText))
                {
                    throw new ArgumentException("A window-title postcondition requires a title substring.", nameof(expectedText));
                }

                break;
        }

        Kind = kind;
        ExpectedText = expectedText;
        ExpectedBool = expectedBool;
        Reference = reference;
    }

    public VerifyAfterPostconditionKind Kind { get; }

    public string? ExpectedText { get; }

    public bool? ExpectedBool { get; }

    public ElementReference? Reference { get; }

    /// <summary>
    /// True when the postcondition is element-based and must be resolved against
    /// a window snapshot; false for window-level postconditions.
    /// </summary>
    public bool IsElementBased => Kind is not (
        VerifyAfterPostconditionKind.WindowAbsent
        or VerifyAfterPostconditionKind.WindowTitleAppears
        or VerifyAfterPostconditionKind.WindowTitleDisappears);

    /// <summary>
    /// True for transition postconditions that require a proven baseline change
    /// and a stable post-action observation.
    /// </summary>
    public bool IsTransition => Kind is (
        VerifyAfterPostconditionKind.ElementAppears
        or VerifyAfterPostconditionKind.ElementDisappears
        or VerifyAfterPostconditionKind.WindowAbsent
        or VerifyAfterPostconditionKind.WindowTitleAppears
        or VerifyAfterPostconditionKind.WindowTitleDisappears);

    public static VerifyAfterPostcondition ValueEquals(string expected, ElementReference reference) =>
        new(VerifyAfterPostconditionKind.ValueEquals, expected, expectedBool: null, reference);

    public static VerifyAfterPostcondition LabelContains(string expected, ElementReference reference) =>
        new(VerifyAfterPostconditionKind.LabelContains, expected, expectedBool: null, reference);

    public static VerifyAfterPostcondition Present(ElementReference reference) =>
        new(VerifyAfterPostconditionKind.Present, expectedText: null, expectedBool: true, reference);

    public static VerifyAfterPostcondition Absent(ElementReference reference) =>
        new(VerifyAfterPostconditionKind.Absent, expectedText: null, expectedBool: false, reference);

    public static VerifyAfterPostcondition Enabled(bool expected, ElementReference reference) =>
        new(VerifyAfterPostconditionKind.Enabled, expectedText: null, expectedBool: expected, reference);

    public static VerifyAfterPostcondition Selected(bool expected, ElementReference reference) =>
        new(VerifyAfterPostconditionKind.Selected, expectedText: null, expectedBool: expected, reference);

    public static VerifyAfterPostcondition ElementAppears(ElementReference reference) =>
        new(VerifyAfterPostconditionKind.ElementAppears, expectedText: null, expectedBool: true, reference);

    public static VerifyAfterPostcondition ElementDisappears(ElementReference reference) =>
        new(VerifyAfterPostconditionKind.ElementDisappears, expectedText: null, expectedBool: false, reference);

    public static VerifyAfterPostcondition WindowAbsent() =>
        new(VerifyAfterPostconditionKind.WindowAbsent, expectedText: null, expectedBool: null, reference: null);

    public static VerifyAfterPostcondition WindowTitleAppears(string titleContains) =>
        new(VerifyAfterPostconditionKind.WindowTitleAppears, titleContains, expectedBool: null, reference: null);

    public static VerifyAfterPostcondition WindowTitleDisappears(string titleContains) =>
        new(VerifyAfterPostconditionKind.WindowTitleDisappears, titleContains, expectedBool: null, reference: null);
}

/// <summary>
/// The action to perform in a <c>verify_after_action</c> request. Exactly one
/// dispatch is described; <see cref="VerifyAfterActionKind.ObserveOnly"/>
/// performs no input and only observes.
/// </summary>
public sealed record VerifyAfterActionSpec
{
    private VerifyAfterActionSpec(
        VerifyAfterActionKind kind,
        ElementReference? target,
        int? x,
        int? y,
        string? text,
        string? key,
        IReadOnlyList<string>? keys,
        ScrollDirection? scrollDirection,
        ScrollStep? scrollStep,
        int scrollAmount)
    {
        if (kind == default || !Enum.IsDefined(kind))
        {
            throw new ArgumentOutOfRangeException(nameof(kind), kind, "An action kind must be defined.");
        }

        switch (kind)
        {
            case VerifyAfterActionKind.ElementClick:
            case VerifyAfterActionKind.SetValue:
            case VerifyAfterActionKind.TypeText:
            case VerifyAfterActionKind.PressKey:
            case VerifyAfterActionKind.Hotkey:
                if (target is null)
                {
                    throw new ArgumentException("An element action requires an element reference.", nameof(target));
                }

                break;
            case VerifyAfterActionKind.CoordinateClick:
                if (x is null || y is null)
                {
                    throw new ArgumentException("A coordinate click requires x and y.", nameof(x));
                }

                break;
            case VerifyAfterActionKind.Scroll:
                if (scrollDirection is null || scrollStep is null || scrollAmount < 1)
                {
                    throw new ArgumentException("A scroll requires a direction, step, and positive amount.", nameof(scrollDirection));
                }

                break;
        }

        if (kind == VerifyAfterActionKind.SetValue && text is null)
        {
            throw new ArgumentException("set_value requires a value.", nameof(text));
        }

        if (kind == VerifyAfterActionKind.TypeText && text is null)
        {
            throw new ArgumentException("type_text requires text.", nameof(text));
        }

        if (kind == VerifyAfterActionKind.PressKey && string.IsNullOrWhiteSpace(key))
        {
            throw new ArgumentException("press_key requires a key.", nameof(key));
        }

        if (kind == VerifyAfterActionKind.Hotkey && (keys is null || keys.Count < 2))
        {
            throw new ArgumentException("hotkey requires at least two keys.", nameof(keys));
        }

        Kind = kind;
        Target = target;
        X = x;
        Y = y;
        Text = text;
        Key = key;
        Keys = keys ?? Array.Empty<string>();
        ScrollDirection = scrollDirection;
        ScrollStep = scrollStep;
        ScrollAmount = scrollAmount;
    }

    public VerifyAfterActionKind Kind { get; }

    public ElementReference? Target { get; }

    public int? X { get; }

    public int? Y { get; }

    public string? Text { get; }

    public string? Key { get; }

    public IReadOnlyList<string> Keys { get; }

    public ScrollDirection? ScrollDirection { get; }

    public ScrollStep? ScrollStep { get; }

    public int ScrollAmount { get; }

    public static VerifyAfterActionSpec ElementClick(ElementReference target) =>
        new(VerifyAfterActionKind.ElementClick, target, x: null, y: null, text: null, key: null, keys: null, scrollDirection: null, scrollStep: null, scrollAmount: 1);

    public static VerifyAfterActionSpec CoordinateClick(int x, int y) =>
        new(VerifyAfterActionKind.CoordinateClick, target: null, x, y, text: null, key: null, keys: null, scrollDirection: null, scrollStep: null, scrollAmount: 1);

    public static VerifyAfterActionSpec SetValue(ElementReference target, string value) =>
        new(VerifyAfterActionKind.SetValue, target, x: null, y: null, text: value, key: null, keys: null, scrollDirection: null, scrollStep: null, scrollAmount: 1);

    public static VerifyAfterActionSpec TypeText(ElementReference target, string text) =>
        new(VerifyAfterActionKind.TypeText, target, x: null, y: null, text, key: null, keys: null, scrollDirection: null, scrollStep: null, scrollAmount: 1);

    public static VerifyAfterActionSpec PressKey(ElementReference target, string key) =>
        new(VerifyAfterActionKind.PressKey, target, x: null, y: null, text: null, key, keys: null, scrollDirection: null, scrollStep: null, scrollAmount: 1);

    public static VerifyAfterActionSpec Hotkey(ElementReference target, IReadOnlyList<string> keys) =>
        new(VerifyAfterActionKind.Hotkey, target, x: null, y: null, text: null, key: null, keys, scrollDirection: null, scrollStep: null, scrollAmount: 1);

    public static VerifyAfterActionSpec Scroll(ScrollDirection direction, ScrollStep step, int amount = 1) =>
        new(VerifyAfterActionKind.Scroll, target: null, x: null, y: null, text: null, key: null, keys: null, direction, step, amount);

    public static VerifyAfterActionSpec ObserveOnly() =>
        new(VerifyAfterActionKind.ObserveOnly, target: null, x: null, y: null, text: null, key: null, keys: null, scrollDirection: null, scrollStep: null, scrollAmount: 1);
}

/// <summary>
/// Optional caller knowledge that pins which window a request means, used to
/// detect PID/HWND reuse or a different application being substituted between
/// request creation and the first capture. These are hints used for validation,
/// never identity by themselves.
/// </summary>
public sealed record WindowIdentityHint
{
    public WindowIdentityHint(string? appName = null, string? titleContains = null)
    {
        if (appName is not null && string.IsNullOrWhiteSpace(appName))
        {
            throw new ArgumentException("An app-name identity hint cannot be blank.", nameof(appName));
        }

        if (titleContains is not null && string.IsNullOrWhiteSpace(titleContains))
        {
            throw new ArgumentException("A title-contains identity hint cannot be blank.", nameof(titleContains));
        }

        if (appName is null && titleContains is null)
        {
            throw new ArgumentException("An identity hint requires an app name or a title substring.", nameof(appName));
        }

        AppName = appName;
        TitleContains = titleContains;
    }

    public string? AppName { get; }

    public string? TitleContains { get; }
}

/// <summary>
/// Handler-level verification policy: how often the settle loop re-observes, how
/// long it keeps polling, and how many consecutive observations confirm a
/// transition postcondition. The operation deadline is always the hard limit.
/// </summary>
public sealed record VerifyAfterActionOptions
{
    public static readonly TimeSpan DefaultPollInterval = TimeSpan.FromMilliseconds(150);
    public static readonly TimeSpan DefaultSettleTimeout = TimeSpan.FromMilliseconds(2000);
    public const int DefaultTransitionConfirmationCount = 2;

    public VerifyAfterActionOptions(
        TimeSpan? pollInterval = null,
        TimeSpan? settleTimeout = null,
        int? transitionConfirmationCount = null)
    {
        if (pollInterval is TimeSpan poll && poll <= TimeSpan.Zero)
        {
            throw new ArgumentOutOfRangeException(nameof(pollInterval), pollInterval, "A polling interval must be positive.");
        }

        if (settleTimeout is TimeSpan settle && settle <= TimeSpan.Zero)
        {
            throw new ArgumentOutOfRangeException(nameof(settleTimeout), settleTimeout, "A settle timeout must be positive.");
        }

        if (transitionConfirmationCount is < 1)
        {
            throw new ArgumentOutOfRangeException(
                nameof(transitionConfirmationCount),
                transitionConfirmationCount,
                "A transition confirmation count must be at least one.");
        }

        PollInterval = pollInterval ?? DefaultPollInterval;
        SettleTimeout = settleTimeout ?? DefaultSettleTimeout;
        TransitionConfirmationCount = transitionConfirmationCount ?? DefaultTransitionConfirmationCount;
    }

    public TimeSpan PollInterval { get; }

    public TimeSpan SettleTimeout { get; }

    /// <summary>
    /// The number of consecutive complete observations that must show the
    /// transitioned state before a transition postcondition commits, so a state
    /// that oscillates during the settle window is not reported as changed.
    /// </summary>
    public int TransitionConfirmationCount { get; }
}

/// <summary>
/// A <c>verify_after_action</c> request: exactly one action and exactly one
/// application-owned postcondition. Validation failures (incomplete or
/// contradictory targets, undefined enums, unsupported delivery modes) are
/// invalid requests and cannot become operation results.
/// </summary>
public sealed record VerifyAfterActionRequest
{
    public VerifyAfterActionRequest(
        CorrelationId correlationId,
        uint pid,
        ulong windowId,
        VerifyAfterActionSpec action,
        VerifyAfterPostcondition postcondition,
        DateTimeOffset? deadlineUtc = null,
        DriverDeliveryMode deliveryMode = DriverDeliveryMode.Background,
        WindowIdentityHint? identityHint = null)
    {
        ArgumentNullException.ThrowIfNull(correlationId);
        ArgumentNullException.ThrowIfNull(action);
        ArgumentNullException.ThrowIfNull(postcondition);

        if (pid == 0)
        {
            throw new ArgumentOutOfRangeException(nameof(pid), pid, "A process id cannot be zero.");
        }

        if (windowId == 0)
        {
            throw new ArgumentOutOfRangeException(nameof(windowId), windowId, "A window id cannot be zero.");
        }

        if (deliveryMode == default || !Enum.IsDefined(deliveryMode) || deliveryMode == DriverDeliveryMode.Unknown)
        {
            throw new ArgumentOutOfRangeException(nameof(deliveryMode), deliveryMode, "Delivery mode must be background or foreground.");
        }

        if (deliveryMode == DriverDeliveryMode.Foreground
            && action.Kind is not (
                VerifyAfterActionKind.ElementClick
                or VerifyAfterActionKind.CoordinateClick
                or VerifyAfterActionKind.ObserveOnly))
        {
            throw new ArgumentException(
                $"Delivery mode foreground is not supported by action {action.Kind}; the driver exposes no foreground/background distinction for this action.",
                nameof(deliveryMode));
        }

        if (deadlineUtc is DateTimeOffset deadline && deadline.Offset != TimeSpan.Zero)
        {
            throw new ArgumentException("Request deadlines must use a UTC offset of zero.", nameof(deadlineUtc));
        }

        CorrelationId = correlationId;
        Pid = pid;
        WindowId = windowId;
        Action = action;
        Postcondition = postcondition;
        DeadlineUtc = deadlineUtc;
        DeliveryMode = deliveryMode;
        IdentityHint = identityHint;
    }

    public CorrelationId CorrelationId { get; }

    public uint Pid { get; }

    public ulong WindowId { get; }

    public VerifyAfterActionSpec Action { get; }

    public VerifyAfterPostcondition Postcondition { get; }

    public DateTimeOffset? DeadlineUtc { get; }

    public DriverDeliveryMode DeliveryMode { get; }

    public WindowIdentityHint? IdentityHint { get; }
}
