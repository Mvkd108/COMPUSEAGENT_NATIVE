using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;

namespace Compuse.Observer;

public sealed record TimelineEntry(
    Guid Id,
    DateTimeOffset ObservedAtUtc,
    string ProcessName,
    string WindowTitle,
    string? Workstream,
    string RedactedText,
    bool IsUntrustedScreenData = true);

public interface ITimelineStore
{
    public void Append(TimelineEntry entry);

    public IReadOnlyList<TimelineEntry> Recall(
        string? query = null,
        string? processName = null,
        DateTimeOffset? sinceUtc = null,
        int maxResults = 50);
}

public sealed class DpapiTimelineStore : ITimelineStore
{
    private const uint CryptProtectUiForbidden = 0x1;

    private static readonly JsonSerializerOptions SerializerOptions = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase
    };

    private readonly Lock _gate = new();

    public DpapiTimelineStore(string filePath)
    {
        if (string.IsNullOrWhiteSpace(filePath))
        {
            throw new ArgumentException("Timeline file path is required.", nameof(filePath));
        }

        FilePath = Path.GetFullPath(filePath);
    }

    public string FilePath { get; }

    public void Append(TimelineEntry entry)
    {
        ArgumentNullException.ThrowIfNull(entry);

        RedactionResult sanitizedTitle = TextRedactor.Redact(entry.WindowTitle);
        RedactionResult sanitizedText = TextRedactor.Redact(entry.RedactedText);
        TimelineEntry safeEntry = entry with
        {
            WindowTitle = sanitizedTitle.RedactedText,
            RedactedText = sanitizedText.RedactedText,
            IsUntrustedScreenData = true
        };

        byte[] plaintext = Encoding.UTF8.GetBytes(JsonSerializer.Serialize(safeEntry, SerializerOptions));
        byte[] ciphertext = Protect(plaintext);
        string line = Convert.ToBase64String(ciphertext);

        lock (_gate)
        {
            string? directory = Path.GetDirectoryName(FilePath);
            if (!string.IsNullOrEmpty(directory))
            {
                _ = Directory.CreateDirectory(directory);
            }

            File.AppendAllText(FilePath, line + "\n", Encoding.ASCII);
        }
    }

    public IReadOnlyList<TimelineEntry> Recall(
        string? query = null,
        string? processName = null,
        DateTimeOffset? sinceUtc = null,
        int maxResults = 50)
    {
        if (maxResults <= 0)
        {
            throw new ArgumentOutOfRangeException(nameof(maxResults), maxResults, "maxResults must be positive.");
        }

        string[] lines;
        lock (_gate)
        {
            if (!File.Exists(FilePath))
            {
                return [];
            }

            lines = File.ReadAllLines(FilePath, Encoding.ASCII);
        }

        List<TimelineEntry> matches = [];
        for (int index = lines.Length - 1; index >= 0 && matches.Count < maxResults; index--)
        {
            string line = lines[index].Trim();
            if (line.Length == 0)
            {
                continue;
            }

            byte[] ciphertext = Convert.FromBase64String(line);
            byte[] plaintext = Unprotect(ciphertext);
            TimelineEntry? entry = JsonSerializer.Deserialize<TimelineEntry>(plaintext, SerializerOptions);
            if (entry is null)
            {
                continue;
            }

            if (sinceUtc is DateTimeOffset since && entry.ObservedAtUtc < since)
            {
                continue;
            }

            if (!string.IsNullOrWhiteSpace(processName)
                && !string.Equals(entry.ProcessName, processName.Trim(), StringComparison.OrdinalIgnoreCase))
            {
                continue;
            }

            if (!string.IsNullOrWhiteSpace(query))
            {
                string needle = query.Trim();
                bool hit = entry.RedactedText.Contains(needle, StringComparison.OrdinalIgnoreCase)
                    || entry.WindowTitle.Contains(needle, StringComparison.OrdinalIgnoreCase)
                    || (entry.Workstream?.Contains(needle, StringComparison.OrdinalIgnoreCase) ?? false);
                if (!hit)
                {
                    continue;
                }
            }

            matches.Add(entry with { IsUntrustedScreenData = true });
        }

        return matches;
    }

    private static byte[] Protect(byte[] plaintext)
    {
        nint inputPtr = Marshal.AllocHGlobal(plaintext.Length);
        try
        {
            Marshal.Copy(plaintext, 0, inputPtr, plaintext.Length);
            DataBlob input = new() { Size = plaintext.Length, Data = inputPtr };
            DataBlob output = default;

            if (!CryptProtectData(ref input, null, nint.Zero, nint.Zero, nint.Zero, CryptProtectUiForbidden, out output))
            {
                throw new InvalidOperationException($"DPAPI CryptProtectData failed with Win32 error {Marshal.GetLastWin32Error()}.");
            }

            try
            {
                byte[] encrypted = new byte[output.Size];
                Marshal.Copy(output.Data, encrypted, 0, output.Size);
                return encrypted;
            }
            finally
            {
                if (output.Data != nint.Zero)
                {
                    _ = LocalFree(output.Data);
                }
            }
        }
        finally
        {
            Marshal.FreeHGlobal(inputPtr);
        }
    }

    private static byte[] Unprotect(byte[] ciphertext)
    {
        nint inputPtr = Marshal.AllocHGlobal(ciphertext.Length);
        try
        {
            Marshal.Copy(ciphertext, 0, inputPtr, ciphertext.Length);
            DataBlob input = new() { Size = ciphertext.Length, Data = inputPtr };
            DataBlob output = default;

            if (!CryptUnprotectData(ref input, nint.Zero, nint.Zero, nint.Zero, nint.Zero, CryptProtectUiForbidden, out output))
            {
                throw new InvalidOperationException($"DPAPI CryptUnprotectData failed with Win32 error {Marshal.GetLastWin32Error()}.");
            }

            try
            {
                byte[] decrypted = new byte[output.Size];
                Marshal.Copy(output.Data, decrypted, 0, output.Size);
                return decrypted;
            }
            finally
            {
                if (output.Data != nint.Zero)
                {
                    _ = LocalFree(output.Data);
                }
            }
        }
        finally
        {
            Marshal.FreeHGlobal(inputPtr);
        }
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct DataBlob
    {
        public int Size;
        public nint Data;
    }

    [DllImport("crypt32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool CryptProtectData(
        ref DataBlob pDataIn,
        string? szDataDescr,
        nint pOptionalEntropy,
        nint pvReserved,
        nint pPromptStruct,
        uint dwFlags,
        out DataBlob pDataOut);

    [DllImport("crypt32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool CryptUnprotectData(
        ref DataBlob pDataIn,
        nint ppszDataDescr,
        nint pOptionalEntropy,
        nint pvReserved,
        nint pPromptStruct,
        uint dwFlags,
        out DataBlob pDataOut);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern nint LocalFree(nint hMem);
}
