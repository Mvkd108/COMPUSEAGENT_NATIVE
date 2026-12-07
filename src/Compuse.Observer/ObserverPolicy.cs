namespace Compuse.Observer;

public sealed record ObserverPolicy
{
    public ObserverPolicy(
        bool isEnabled = false,
        bool isPaused = false,
        IEnumerable<string>? allowedProcessNames = null,
        IEnumerable<string>? excludedProcessNames = null)
    {
        IsEnabled = isEnabled;
        IsPaused = isPaused;
        AllowedProcessNames = new HashSet<string>(
            (allowedProcessNames ?? []).Where(static name => !string.IsNullOrWhiteSpace(name)).Select(static name => name.Trim()),
            StringComparer.OrdinalIgnoreCase);
        ExcludedProcessNames = new HashSet<string>(
            (excludedProcessNames ?? []).Where(static name => !string.IsNullOrWhiteSpace(name)).Select(static name => name.Trim()),
            StringComparer.OrdinalIgnoreCase);
    }

    public bool IsEnabled { get; }

    public bool IsPaused { get; }

    public IReadOnlySet<string> AllowedProcessNames { get; }

    public IReadOnlySet<string> ExcludedProcessNames { get; }

    public bool IsProcessObserved(string? processName)
    {
        if (!IsEnabled || IsPaused || string.IsNullOrWhiteSpace(processName))
        {
            return false;
        }

        string trimmed = processName.Trim();
        if (ExcludedProcessNames.Contains(trimmed))
        {
            return false;
        }

        return AllowedProcessNames.Contains(trimmed);
    }

    public static ObserverPolicy DefaultDeveloperSwitchboard(bool isEnabled = false, bool isPaused = false)
    {
        return new ObserverPolicy(
            isEnabled: isEnabled,
            isPaused: isPaused,
            allowedProcessNames:
            [
                "WindowsTerminal",
                "pwsh",
                "powershell",
                "cmd",
                "Code",
                "Cursor",
                "conhost"
            ]);
    }
}
