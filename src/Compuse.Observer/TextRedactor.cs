using System.Text.RegularExpressions;

namespace Compuse.Observer;

public sealed record RedactionResult(string RedactedText, int RedactionCount);

public static partial class TextRedactor
{
    public const string PasswordPlaceholder = "[REDACTED_PASSWORD]";
    public const string SecretPlaceholder = "[REDACTED]";

    public static RedactionResult Redact(string? input, bool isPasswordField = false)
    {
        if (isPasswordField)
        {
            return new RedactionResult(PasswordPlaceholder, 1);
        }

        if (string.IsNullOrEmpty(input))
        {
            return new RedactionResult(string.Empty, 0);
        }

        int count = 0;
        string current = input;

        current = ApplyPattern(current, PrivateKeyBlockRegex(), ref count);
        current = ApplyPattern(current, KnownApiKeyRegex(), ref count);
        current = ApplyPattern(current, BearerTokenRegex(), ref count);
        current = ApplyPattern(current, JwtRegex(), ref count);
        current = ApplyPattern(current, KeyValueSecretRegex(), ref count);
        current = ApplyPattern(current, CardNumberRegex(), ref count);

        return new RedactionResult(current, count);
    }

    private static string ApplyPattern(string input, Regex pattern, ref int count)
    {
        int localCount = 0;
        string replaced = pattern.Replace(input, match =>
        {
            localCount++;
            if (match.Groups.Count > 1 && match.Groups[1].Success)
            {
                return match.Groups[1].Value + SecretPlaceholder;
            }

            return SecretPlaceholder;
        });

        count += localCount;
        return replaced;
    }

    [GeneratedRegex(@"-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z0-9 ]*PRIVATE KEY-----", RegexOptions.CultureInvariant)]
    private static partial Regex PrivateKeyBlockRegex();

    [GeneratedRegex(@"\b(?:sk-(?:proj-|ant-)?[A-Za-z0-9_\-]{16,}|gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|AKIA[0-9A-Z]{16}|AIza[0-9A-Za-z\-_]{20,})\b", RegexOptions.CultureInvariant)]
    private static partial Regex KnownApiKeyRegex();

    [GeneratedRegex(@"(\bBearer\s+)[A-Za-z0-9\-\._~\+\/]+=*", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex BearerTokenRegex();

    [GeneratedRegex(@"\beyJ[A-Za-z0-9\-_]{8,}\.eyJ[A-Za-z0-9\-_]{8,}\.[A-Za-z0-9\-_]{8,}\b", RegexOptions.CultureInvariant)]
    private static partial Regex JwtRegex();

    [GeneratedRegex(@"(\b(?:password|passwd|pwd|api[_-]?key|secret|access[_-]?token|refresh[_-]?token)\s*[:=]\s*)[^\s,;""']+", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant)]
    private static partial Regex KeyValueSecretRegex();

    [GeneratedRegex(@"\b(?:\d[ -]*?){13,19}\b", RegexOptions.CultureInvariant)]
    private static partial Regex CardNumberRegex();
}
