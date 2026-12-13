using System.Collections.Concurrent;
using System.Diagnostics;
using System.Text;
using System.Text.Json;

namespace Compuse.AgentLoop;

public sealed class StdioMcpToolClient : IMcpToolClient, IAsyncDisposable
{
    private readonly McpServerRegistry _registry;
    private readonly ConcurrentDictionary<string, ServerSlot> _slots = new(StringComparer.OrdinalIgnoreCase);
    private int _disposed;

    public StdioMcpToolClient(McpServerRegistry registry)
    {
        ArgumentNullException.ThrowIfNull(registry);
        _registry = registry;
    }

    public async ValueTask<McpToolExecutionResult> CallToolAsync(
        McpToolCall request,
        CancellationToken cancellationToken)
    {
        ArgumentNullException.ThrowIfNull(request);
        ObjectDisposedException.ThrowIf(Volatile.Read(ref _disposed) != 0, this);

        if (!_registry.TryGet(request.ServerName, out McpServerConfig? config) || config is null)
        {
            return new McpToolExecutionResult(
                Succeeded: false,
                VerifiedObservationCode: null,
                ObservedSummary: null,
                ErrorCode: AgentLoopCode.McpToolUnavailable,
                ErrorDetail: $"No MCP server is registered for '{request.ServerName}'.",
                DispatchMayHaveOccurred: false);
        }

        JsonElement argumentsElement;
        try
        {
            using JsonDocument argumentsDocument = JsonDocument.Parse(request.ArgumentsJson);
            if (argumentsDocument.RootElement.ValueKind != JsonValueKind.Object)
            {
                return new McpToolExecutionResult(
                    Succeeded: false,
                    VerifiedObservationCode: null,
                    ObservedSummary: null,
                    ErrorCode: AgentLoopCode.McpInvalidArguments,
                    ErrorDetail: "MCP tool arguments must be a JSON object.",
                    DispatchMayHaveOccurred: false);
            }

            argumentsElement = argumentsDocument.RootElement.Clone();
        }
        catch (JsonException ex)
        {
            return new McpToolExecutionResult(
                Succeeded: false,
                VerifiedObservationCode: null,
                ObservedSummary: null,
                ErrorCode: AgentLoopCode.McpInvalidArguments,
                ErrorDetail: $"Invalid MCP tool arguments JSON: {ex.Message}",
                DispatchMayHaveOccurred: false);
        }

        ServerSlot slot = _slots.GetOrAdd(config.ServerName, static (_, cfg) => new ServerSlot(cfg), config);
        return await slot.CallToolAsync(request, argumentsElement, cancellationToken).ConfigureAwait(false);
    }

    public async ValueTask DisposeAsync()
    {
        if (Interlocked.Exchange(ref _disposed, 1) != 0)
        {
            return;
        }

        foreach (ServerSlot slot in _slots.Values)
        {
            await slot.DisposeAsync().ConfigureAwait(false);
        }

        _slots.Clear();
    }

    private sealed class ServerSlot : IAsyncDisposable
    {
        private readonly McpServerConfig _config;
        private readonly SemaphoreSlim _gate = new(1, 1);
        private StdioMcpSession? _session;

        public ServerSlot(McpServerConfig config)
        {
            _config = config;
        }

        public async Task<McpToolExecutionResult> CallToolAsync(
            McpToolCall request,
            JsonElement arguments,
            CancellationToken cancellationToken)
        {
            await _gate.WaitAsync(cancellationToken).ConfigureAwait(false);
            try
            {
                using CancellationTokenSource timeoutCts = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
                timeoutCts.CancelAfter(_config.CallTimeout);
                CancellationToken callToken = timeoutCts.Token;

                if (_session is null || _session.HasExited)
                {
                    await ResetSessionAsync().ConfigureAwait(false);
                    try
                    {
                        StdioMcpSession started = new(_config);
                        await started.InitializeAsync(callToken).ConfigureAwait(false);
                        _session = started;
                    }
                    catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
                    {
                        await ResetSessionAsync().ConfigureAwait(false);
                        throw;
                    }
                    catch (Exception ex)
                    {
                        await ResetSessionAsync().ConfigureAwait(false);
                        return new McpToolExecutionResult(
                            Succeeded: false,
                            VerifiedObservationCode: null,
                            ObservedSummary: null,
                            ErrorCode: AgentLoopCode.McpToolUnavailable,
                            ErrorDetail: $"Failed to start MCP server '{_config.ServerName}': {ex.Message}",
                            DispatchMayHaveOccurred: false);
                    }
                }

                bool dispatched = false;
                long requestId = 0;
                try
                {
                    (requestId, JsonDocument response) = await _session.SendToolCallAsync(
                        request.ToolName,
                        arguments,
                        () => dispatched = true,
                        callToken).ConfigureAwait(false);

                    using (response)
                    {
                        return ParseToolCallResponse(request, response.RootElement);
                    }
                }
                catch (OperationCanceledException)
                {
                    if (dispatched && requestId > 0)
                    {
                        await _session.TrySendCancelledAsync(requestId).ConfigureAwait(false);
                    }

                    await ResetSessionAsync().ConfigureAwait(false);

                    if (cancellationToken.IsCancellationRequested)
                    {
                        throw;
                    }

                    return new McpToolExecutionResult(
                        Succeeded: false,
                        VerifiedObservationCode: null,
                        ObservedSummary: null,
                        ErrorCode: AgentLoopCode.Cancelled,
                        ErrorDetail: $"MCP tool '{request.ServerName}/{request.ToolName}' timed out after {_config.CallTimeout.TotalSeconds:0.##}s.",
                        DispatchMayHaveOccurred: dispatched);
                }
                catch (Exception ex)
                {
                    string diagnostics = _session?.GetDiagnostics() ?? string.Empty;
                    await ResetSessionAsync().ConfigureAwait(false);
                    string detail = string.IsNullOrWhiteSpace(diagnostics)
                        ? ex.Message
                        : $"{ex.Message} (stderr: {diagnostics})";
                    return new McpToolExecutionResult(
                        Succeeded: false,
                        VerifiedObservationCode: null,
                        ObservedSummary: null,
                        ErrorCode: AgentLoopCode.McpProtocolError,
                        ErrorDetail: detail,
                        DispatchMayHaveOccurred: dispatched);
                }
            }
            finally
            {
                _ = _gate.Release();
            }
        }

        public async ValueTask DisposeAsync()
        {
            await _gate.WaitAsync().ConfigureAwait(false);
            try
            {
                await ResetSessionAsync().ConfigureAwait(false);
            }
            finally
            {
                _ = _gate.Release();
                _gate.Dispose();
            }
        }

        private async Task ResetSessionAsync()
        {
            if (_session is not null)
            {
                StdioMcpSession existing = _session;
                _session = null;
                await existing.DisposeAsync().ConfigureAwait(false);
            }
        }

        private static McpToolExecutionResult ParseToolCallResponse(McpToolCall request, JsonElement root)
        {
            bool possiblyMutated = request.Risk != AgentActionRisk.LocalReadOnly;

            if (root.TryGetProperty("error", out JsonElement errorElement) && errorElement.ValueKind == JsonValueKind.Object)
            {
                string message = TryReadString(errorElement, "message")
                    ?? $"MCP server '{request.ServerName}' returned a JSON-RPC error.";
                return new McpToolExecutionResult(
                    Succeeded: false,
                    VerifiedObservationCode: null,
                    ObservedSummary: null,
                    ErrorCode: AgentLoopCode.McpToolFailed,
                    ErrorDetail: message,
                    DispatchMayHaveOccurred: possiblyMutated);
            }

            if (!root.TryGetProperty("result", out JsonElement resultElement) || resultElement.ValueKind != JsonValueKind.Object)
            {
                return new McpToolExecutionResult(
                    Succeeded: false,
                    VerifiedObservationCode: null,
                    ObservedSummary: null,
                    ErrorCode: AgentLoopCode.McpProtocolError,
                    ErrorDetail: $"MCP server '{request.ServerName}' returned a response without a result object.",
                    DispatchMayHaveOccurred: possiblyMutated);
            }

            string? textSummary = ExtractTextSummary(resultElement);
            bool isError = resultElement.TryGetProperty("isError", out JsonElement isErrorElement)
                && isErrorElement.ValueKind == JsonValueKind.True;

            if (isError)
            {
                string detail = textSummary ?? $"MCP tool '{request.ServerName}/{request.ToolName}' reported isError=true.";
                return new McpToolExecutionResult(
                    Succeeded: false,
                    VerifiedObservationCode: null,
                    ObservedSummary: null,
                    ErrorCode: AgentLoopCode.McpToolFailed,
                    ErrorDetail: detail,
                    DispatchMayHaveOccurred: possiblyMutated);
            }

            string? observationCode = ExtractVerifiedObservationCode(resultElement);
            string? structuredSummary = ExtractStructuredSummary(resultElement);
            string? summary = structuredSummary ?? textSummary;

            return new McpToolExecutionResult(
                Succeeded: true,
                VerifiedObservationCode: observationCode,
                ObservedSummary: summary,
                ErrorCode: null,
                ErrorDetail: null,
                DispatchMayHaveOccurred: false);
        }

        private static string? ExtractVerifiedObservationCode(JsonElement resultElement)
        {
            if (resultElement.TryGetProperty("structuredContent", out JsonElement structured)
                && structured.ValueKind == JsonValueKind.Object)
            {
                string? code = TryReadString(structured, "verified_observation_code")
                    ?? TryReadString(structured, "observation_code");
                if (!string.IsNullOrWhiteSpace(code))
                {
                    return code.Trim();
                }
            }

            if (resultElement.TryGetProperty("_meta", out JsonElement meta)
                && meta.ValueKind == JsonValueKind.Object)
            {
                string? code = TryReadString(meta, "verified_observation_code")
                    ?? TryReadString(meta, "observation_code");
                if (!string.IsNullOrWhiteSpace(code))
                {
                    return code.Trim();
                }
            }

            return null;
        }

        private static string? ExtractStructuredSummary(JsonElement resultElement)
        {
            if (resultElement.TryGetProperty("structuredContent", out JsonElement structured)
                && structured.ValueKind == JsonValueKind.Object)
            {
                string? summary = TryReadString(structured, "summary")
                    ?? TryReadString(structured, "observed_summary");
                if (!string.IsNullOrWhiteSpace(summary))
                {
                    return summary.Trim();
                }
            }

            return null;
        }

        private static string? ExtractTextSummary(JsonElement resultElement)
        {
            if (!resultElement.TryGetProperty("content", out JsonElement content)
                || content.ValueKind != JsonValueKind.Array)
            {
                return null;
            }

            StringBuilder builder = new();
            foreach (JsonElement item in content.EnumerateArray())
            {
                if (item.ValueKind != JsonValueKind.Object)
                {
                    continue;
                }

                string? text = TryReadString(item, "text");
                if (!string.IsNullOrWhiteSpace(text))
                {
                    if (builder.Length > 0)
                    {
                        _ = builder.Append('\n');
                    }

                    _ = builder.Append(text.Trim());
                }
            }

            return builder.Length > 0 ? builder.ToString() : null;
        }

        private static string? TryReadString(JsonElement obj, string propertyName)
        {
            if (obj.TryGetProperty(propertyName, out JsonElement value) && value.ValueKind == JsonValueKind.String)
            {
                return value.GetString();
            }

            return null;
        }
    }

    private sealed class StdioMcpSession : IAsyncDisposable
    {
        private const int ReadChunkBytes = 8192;
        private static readonly byte[] Newline = [(byte)'\n'];

        private readonly Process _process;
        private readonly int _maxMessageBytes;
        private readonly int _maxDiagnosticBytes;
        private readonly StringBuilder _diagnostics = new();
        private readonly Lock _diagnosticGate = new();
        private readonly List<byte> _buffer = [];
        private readonly Task _stderrTask;
        private long _nextId;
        private bool _closed;

        public StdioMcpSession(McpServerConfig config)
        {
            ProcessStartInfo startInfo = new()
            {
                FileName = config.ExecutablePath,
                UseShellExecute = false,
                RedirectStandardInput = true,
                RedirectStandardOutput = true,
                RedirectStandardError = true,
                CreateNoWindow = true
            };

            if (!string.IsNullOrWhiteSpace(config.WorkingDirectory))
            {
                startInfo.WorkingDirectory = config.WorkingDirectory;
            }

            foreach (string argument in config.Arguments)
            {
                startInfo.ArgumentList.Add(argument);
            }

            foreach (KeyValuePair<string, string> pair in config.EnvironmentVariables)
            {
                startInfo.Environment[pair.Key] = pair.Value;
            }

            _process = new Process { StartInfo = startInfo };
            _maxMessageBytes = config.MaxMessageBytes;
            _maxDiagnosticBytes = config.MaxDiagnosticBytes;

            if (!_process.Start())
            {
                throw new InvalidOperationException($"Could not start MCP server '{config.ExecutablePath}'.");
            }

            _stderrTask = DrainStandardErrorAsync();
        }

        public bool HasExited
        {
            get
            {
                try
                {
                    return _process.HasExited;
                }
                catch (InvalidOperationException)
                {
                    return true;
                }
            }
        }

        public async Task InitializeAsync(CancellationToken cancellationToken)
        {
            long id = Interlocked.Increment(ref _nextId);
            byte[] initPayload = JsonSerializer.SerializeToUtf8Bytes(new
            {
                jsonrpc = "2.0",
                id,
                method = "initialize",
                @params = new
                {
                    protocolVersion = "2024-11-05",
                    capabilities = new { },
                    clientInfo = new
                    {
                        name = "compuse-agent-loop",
                        version = "1.0.0"
                    }
                }
            });

            await WriteLineAsync(initPayload, cancellationToken).ConfigureAwait(false);
            using JsonDocument initResponse = await ReadResponseForIdAsync(id, cancellationToken).ConfigureAwait(false);
            if (initResponse.RootElement.TryGetProperty("error", out JsonElement errorElement)
                && errorElement.ValueKind == JsonValueKind.Object)
            {
                string message = errorElement.TryGetProperty("message", out JsonElement msg) && msg.ValueKind == JsonValueKind.String
                    ? msg.GetString() ?? "initialize failed"
                    : "initialize failed";
                throw new InvalidOperationException($"MCP initialize failed: {message}");
            }

            byte[] initializedNotification = JsonSerializer.SerializeToUtf8Bytes(new
            {
                jsonrpc = "2.0",
                method = "notifications/initialized"
            });

            await WriteLineAsync(initializedNotification, cancellationToken).ConfigureAwait(false);
        }

        public async Task<(long RequestId, JsonDocument Response)> SendToolCallAsync(
            string toolName,
            JsonElement arguments,
            Action onDispatched,
            CancellationToken cancellationToken)
        {
            long id = Interlocked.Increment(ref _nextId);
            byte[] payload = JsonSerializer.SerializeToUtf8Bytes(new
            {
                jsonrpc = "2.0",
                id,
                method = "tools/call",
                @params = new
                {
                    name = toolName,
                    arguments
                }
            });

            await WriteLineAsync(payload, cancellationToken).ConfigureAwait(false);
            onDispatched();
            JsonDocument response = await ReadResponseForIdAsync(id, cancellationToken).ConfigureAwait(false);
            return (id, response);
        }

        public async Task TrySendCancelledAsync(long requestId)
        {
            try
            {
                byte[] payload = JsonSerializer.SerializeToUtf8Bytes(new
                {
                    jsonrpc = "2.0",
                    method = "notifications/cancelled",
                    @params = new
                    {
                        requestId,
                        reason = "Cancelled by Compuse AgentLoop"
                    }
                });

                using CancellationTokenSource cts = new(TimeSpan.FromMilliseconds(250));
                await WriteLineAsync(payload, cts.Token).ConfigureAwait(false);
            }
            catch (Exception)
            {
            }
        }

        public string GetDiagnostics()
        {
            lock (_diagnosticGate)
            {
                return _diagnostics.ToString();
            }
        }

        public ValueTask DisposeAsync()
        {
            CloseInput();
            try
            {
                if (!_process.HasExited)
                {
                    _process.Kill(entireProcessTree: true);
                }
            }
            catch (Exception)
            {
            }

            _process.Dispose();
            _ = _stderrTask;
            return ValueTask.CompletedTask;
        }

        private async Task<JsonDocument> ReadResponseForIdAsync(long expectedId, CancellationToken cancellationToken)
        {
            while (true)
            {
                byte[] line = await ReadLineAsync(cancellationToken).ConfigureAwait(false)
                    ?? throw new IOException("MCP server closed stdout before returning a response.");

                if (line.Length == 0)
                {
                    continue;
                }

                JsonDocument document = JsonDocument.Parse(line);
                if (document.RootElement.ValueKind == JsonValueKind.Object
                    && document.RootElement.TryGetProperty("id", out JsonElement idElement)
                    && idElement.ValueKind == JsonValueKind.Number
                    && idElement.TryGetInt64(out long responseId)
                    && responseId == expectedId)
                {
                    return document;
                }

                document.Dispose();
            }
        }

        private async Task<byte[]?> ReadLineAsync(CancellationToken cancellationToken)
        {
            Stream stream = _process.StandardOutput.BaseStream;
            byte[] chunk = new byte[ReadChunkBytes];
            while (true)
            {
                int newline = FindNewline();
                if (newline >= 0)
                {
                    return TakeLine(newline);
                }

                if (_buffer.Count > _maxMessageBytes)
                {
                    throw new InvalidDataException($"MCP server message exceeded {_maxMessageBytes} bytes.");
                }

                int read = await stream.ReadAsync(chunk, cancellationToken).ConfigureAwait(false);
                if (read == 0)
                {
                    if (_buffer.Count == 0)
                    {
                        return null;
                    }

                    if (_buffer.Count > _maxMessageBytes)
                    {
                        throw new InvalidDataException($"MCP server message exceeded {_maxMessageBytes} bytes.");
                    }

                    byte[] final = _buffer.ToArray();
                    _buffer.Clear();
                    return final;
                }

                _buffer.AddRange(chunk.AsSpan(0, read));
            }
        }

        private async ValueTask WriteLineAsync(ReadOnlyMemory<byte> line, CancellationToken cancellationToken)
        {
            Stream stream = _process.StandardInput.BaseStream;
            await stream.WriteAsync(line, cancellationToken).ConfigureAwait(false);
            await stream.WriteAsync(Newline, cancellationToken).ConfigureAwait(false);
            await stream.FlushAsync(cancellationToken).ConfigureAwait(false);
        }

        private void CloseInput()
        {
            if (_closed)
            {
                return;
            }

            _closed = true;
            try
            {
                _process.StandardInput.Close();
            }
            catch (Exception)
            {
            }
        }

        private int FindNewline()
        {
            for (int index = 0; index < _buffer.Count; index++)
            {
                if (_buffer[index] == (byte)'\n')
                {
                    return index;
                }
            }

            return -1;
        }

        private byte[] TakeLine(int newline)
        {
            int length = newline;
            if (length > 0 && _buffer[length - 1] == (byte)'\r')
            {
                length--;
            }

            byte[] line = new byte[length];
            if (length > 0)
            {
                _buffer.CopyTo(0, line, 0, length);
            }

            _buffer.RemoveRange(0, newline + 1);
            return line;
        }

        private async Task DrainStandardErrorAsync()
        {
            try
            {
                while (true)
                {
                    string? line = await _process.StandardError.ReadLineAsync().ConfigureAwait(false);
                    if (line is null)
                    {
                        break;
                    }

                    lock (_diagnosticGate)
                    {
                        if (_diagnostics.Length + line.Length + 1 > _maxDiagnosticBytes)
                        {
                            _ = _diagnostics.Remove(0, Math.Max(0, _diagnostics.Length + line.Length + 1 - _maxDiagnosticBytes));
                        }

                        if (_diagnostics.Length > 0)
                        {
                            _ = _diagnostics.Append('\n');
                        }

                        _ = _diagnostics.Append(line);
                    }
                }
            }
            catch (Exception)
            {
            }
        }
    }
}
