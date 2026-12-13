using System.IO.Pipes;
using System.Security.AccessControl;
using System.Security.Principal;
using System.Text;
using System.Text.Json;

namespace Compuse.Cli;

internal sealed record DaemonRequest(
    string Command,
    string? Query = null,
    string? SessionId = null,
    string? Source = null,
    string? State = null,
    string? Title = null,
    string? Reason = null);

internal sealed record DaemonResponse(
    bool Ok,
    string Status,
    string PayloadJson);

internal sealed class CompuseDaemonServer : IAsyncDisposable
{
    private static readonly JsonSerializerOptions SerializerOptions = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase
    };

    private readonly Func<DaemonRequest, CancellationToken, Task<DaemonResponse>> _handler;
    private readonly CancellationTokenSource _cts = new();
    private readonly Task _acceptLoop;
    private bool _disposed;

    public CompuseDaemonServer(
        string pipeName,
        Func<DaemonRequest, CancellationToken, Task<DaemonResponse>> handler)
    {
        if (string.IsNullOrWhiteSpace(pipeName))
        {
            throw new ArgumentException("Pipe name is required.", nameof(pipeName));
        }

        ArgumentNullException.ThrowIfNull(handler);
        PipeName = pipeName.Trim();
        _handler = handler;
        _acceptLoop = Task.Run(() => AcceptLoopAsync(_cts.Token));
    }

    public string PipeName { get; }

    public static string DefaultPipeName()
    {
        string user = Environment.UserName;
        StringBuilder safe = new("compuse-daemon-");
        foreach (char ch in user)
        {
            if (char.IsLetterOrDigit(ch) || ch == '-' || ch == '_')
            {
                _ = safe.Append(ch);
            }
        }

        return safe.ToString();
    }

    public async ValueTask DisposeAsync()
    {
        if (_disposed)
        {
            return;
        }

        _disposed = true;
        await _cts.CancelAsync().ConfigureAwait(false);
        try
        {
            await _acceptLoop.ConfigureAwait(false);
        }
        catch (Exception)
        {
        }

        _cts.Dispose();
    }

    private async Task AcceptLoopAsync(CancellationToken cancellationToken)
    {
        while (!cancellationToken.IsCancellationRequested)
        {
            NamedPipeServerStream? pipe = null;
            try
            {
                pipe = CreateCurrentUserPipe(PipeName);
                await pipe.WaitForConnectionAsync(cancellationToken).ConfigureAwait(false);
                await HandleConnectionAsync(pipe, cancellationToken).ConfigureAwait(false);
            }
            catch (OperationCanceledException)
            {
                break;
            }
            catch (Exception)
            {
            }
            finally
            {
                if (pipe is not null)
                {
                    await pipe.DisposeAsync().ConfigureAwait(false);
                }
            }
        }
    }

    private async Task HandleConnectionAsync(NamedPipeServerStream pipe, CancellationToken cancellationToken)
    {
        using StreamReader reader = new(pipe, Encoding.UTF8, detectEncodingFromByteOrderMarks: false, bufferSize: 4096, leaveOpen: true);
        using StreamWriter writer = new(pipe, new UTF8Encoding(encoderShouldEmitUTF8Identifier: false), bufferSize: 4096, leaveOpen: true);

        string? line = await reader.ReadLineAsync(cancellationToken).ConfigureAwait(false);
        if (string.IsNullOrWhiteSpace(line))
        {
            return;
        }

        DaemonResponse response;
        try
        {
            DaemonRequest? request = JsonSerializer.Deserialize<DaemonRequest>(line, SerializerOptions);
            response = request is null || string.IsNullOrWhiteSpace(request.Command)
                ? new DaemonResponse(false, "invalid_request", "{}")
                : await _handler(request, cancellationToken).ConfigureAwait(false);
        }
        catch (Exception ex)
        {
            response = new DaemonResponse(false, "error", JsonSerializer.Serialize(new { error = ex.Message }, SerializerOptions));
        }

        string serialized = JsonSerializer.Serialize(response, SerializerOptions);
        await writer.WriteLineAsync(serialized.AsMemory(), cancellationToken).ConfigureAwait(false);
        await writer.FlushAsync(cancellationToken).ConfigureAwait(false);
    }

    private static NamedPipeServerStream CreateCurrentUserPipe(string pipeName)
    {
        SecurityIdentifier? currentUser = WindowsIdentity.GetCurrent().User
            ?? throw new InvalidOperationException("Could not resolve current Windows user SID.");

        PipeSecurity security = new();
        security.AddAccessRule(new PipeAccessRule(
            currentUser,
            PipeAccessRights.FullControl,
            AccessControlType.Allow));

        return NamedPipeServerStreamAcl.Create(
            pipeName,
            PipeDirection.InOut,
            maxNumberOfServerInstances: 4,
            PipeTransmissionMode.Byte,
            PipeOptions.Asynchronous,
            inBufferSize: 16384,
            outBufferSize: 16384,
            security);
    }
}

internal static class CompuseDaemonClient
{
    private static readonly JsonSerializerOptions SerializerOptions = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase
    };

    public static async Task<DaemonResponse> SendAsync(
        string pipeName,
        DaemonRequest request,
        TimeSpan? timeout = null,
        CancellationToken cancellationToken = default)
    {
        ArgumentNullException.ThrowIfNull(request);
        int timeoutMs = checked((int)(timeout ?? TimeSpan.FromSeconds(5)).TotalMilliseconds);

        using NamedPipeClientStream client = new(".", pipeName, PipeDirection.InOut, PipeOptions.Asynchronous);
        await client.ConnectAsync(timeoutMs, cancellationToken).ConfigureAwait(false);

        using StreamWriter writer = new(client, new UTF8Encoding(encoderShouldEmitUTF8Identifier: false), bufferSize: 4096, leaveOpen: true);
        using StreamReader reader = new(client, Encoding.UTF8, detectEncodingFromByteOrderMarks: false, bufferSize: 4096, leaveOpen: true);

        string line = JsonSerializer.Serialize(request, SerializerOptions);
        await writer.WriteLineAsync(line.AsMemory(), cancellationToken).ConfigureAwait(false);
        await writer.FlushAsync(cancellationToken).ConfigureAwait(false);

        string? responseLine = await reader.ReadLineAsync(cancellationToken).ConfigureAwait(false);
        if (string.IsNullOrWhiteSpace(responseLine))
        {
            return new DaemonResponse(false, "empty_response", "{}");
        }

        return JsonSerializer.Deserialize<DaemonResponse>(responseLine, SerializerOptions)
            ?? new DaemonResponse(false, "invalid_response", "{}");
    }
}
