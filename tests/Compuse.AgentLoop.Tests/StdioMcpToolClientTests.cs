using Compuse.Contracts;
using Compuse.Runtime;

namespace Compuse.AgentLoop.Tests;

[TestClass]
public sealed class StdioMcpToolClientTests
{
    private const string PowerShell = "powershell.exe";

    private const string FakeMcpServerScript = """
        $reader = [Console]::In
        $writer = [Console]::Out
        while ($null -ne ($line = $reader.ReadLine())) {
            if ([string]::IsNullOrWhiteSpace($line)) { continue }
            $msg = $line | ConvertFrom-Json
            if ($msg.method -eq 'initialize') {
                $resp = @{
                    jsonrpc = '2.0'
                    id = $msg.id
                    result = @{
                        protocolVersion = '2024-11-05'
                        capabilities = @{ tools = @{} }
                        serverInfo = @{ name = 'fake-mcp'; version = '1.0.0' }
                    }
                } | ConvertTo-Json -Compress -Depth 6
                $writer.WriteLine($resp)
                $writer.Flush()
            }
            elseif ($msg.method -eq 'tools/call') {
                $tool = $msg.params.name
                if ($tool -eq 'verified_write') {
                    $notif = @{ jsonrpc = '2.0'; method = 'notifications/progress'; params = @{ step = 1 } } | ConvertTo-Json -Compress -Depth 4
                    $writer.WriteLine($notif)
                    $writer.Flush()
                    $resp = @{
                        jsonrpc = '2.0'
                        id = $msg.id
                        result = @{
                            content = @(@{ type = 'text'; text = ('wrote:' + $msg.params.arguments.path) })
                            structuredContent = @{
                                verified_observation_code = 'file_written_observed'
                                summary = ('Observed file at ' + $msg.params.arguments.path)
                            }
                        }
                    } | ConvertTo-Json -Compress -Depth 6
                    $writer.WriteLine($resp)
                    $writer.Flush()
                }
                elseif ($tool -eq 'unverified_ok') {
                    $resp = @{
                        jsonrpc = '2.0'
                        id = $msg.id
                        result = @{
                            content = @(@{ type = 'text'; text = 'ok without proof' })
                        }
                    } | ConvertTo-Json -Compress -Depth 6
                    $writer.WriteLine($resp)
                    $writer.Flush()
                }
                elseif ($tool -eq 'tool_error') {
                    $resp = @{
                        jsonrpc = '2.0'
                        id = $msg.id
                        result = @{
                            isError = $true
                            content = @(@{ type = 'text'; text = 'permission denied by server' })
                        }
                    } | ConvertTo-Json -Compress -Depth 6
                    $writer.WriteLine($resp)
                    $writer.Flush()
                }
                elseif ($tool -eq 'hang') {
                    Start-Sleep -Seconds 30
                }
            }
        }
        """;

    [TestMethod]
    public async Task CallToolAsyncRefusesUnregisteredServerWithoutDispatch()
    {
        McpServerRegistry registry = new([]);
        await using StdioMcpToolClient client = new(registry);

        McpToolExecutionResult result = await client.CallToolAsync(
            new McpToolCall("missing", "ping", "{}", AgentActionRisk.LocalReadOnly, "Ping missing server"),
            CancellationToken.None);

        Assert.IsFalse(result.Succeeded);
        Assert.AreEqual(AgentLoopCode.McpToolUnavailable, result.ErrorCode);
        Assert.IsFalse(result.DispatchMayHaveOccurred);
    }

    [TestMethod]
    public async Task CallToolAsyncRejectsInvalidArgumentsJsonBeforeDispatch()
    {
        McpServerRegistry registry = new([CreateServerConfig("files")]);
        await using StdioMcpToolClient client = new(registry);

        McpToolExecutionResult result = await client.CallToolAsync(
            new McpToolCall("files", "verified_write", "not-json", AgentActionRisk.LocalMutating, "Bad JSON"),
            CancellationToken.None);

        Assert.IsFalse(result.Succeeded);
        Assert.AreEqual(AgentLoopCode.McpInvalidArguments, result.ErrorCode);
        Assert.IsFalse(result.DispatchMayHaveOccurred);
    }

    [TestMethod]
    public async Task CallToolAsyncExecutesVerifiedToolAgainstRealStdioProcessAndCommitsInRunner()
    {
        McpServerRegistry registry = new([CreateServerConfig("files")]);
        await using StdioMcpToolClient client = new(registry);
        await using OperationRuntime runtime = new(new SystemOperationClock());
        AgentTaskRunner runner = new(runtime, mcpToolClient: client);

        AgentTaskRequest request = new(
            CorrelationId.New(),
            "Write file through real stdio MCP server",
            [
                AgentPlanStep.FromMcpTool(new McpToolCall(
                    "files",
                    "verified_write",
                    "{\"path\":\"draft.mp4\"}",
                    AgentActionRisk.LocalMutating,
                    "Write draft file"))
            ]);

        AgentTaskReport report = await runner.ExecuteAsync(request, CancellationToken.None);

        Assert.AreEqual(OperationOutcome.Committed, report.Result.Outcome);
        Assert.AreEqual(1, report.Trace.Count);
        Assert.AreEqual("file_written_observed", report.Trace[0].ObservedEffectCode);
        Assert.AreEqual("Observed file at draft.mp4", report.Trace[0].ObservedEffectDetail);
    }

    [TestMethod]
    public async Task CallToolAsyncReturnsIndeterminateWhenServerOmitsVerifiedObservationCode()
    {
        McpServerRegistry registry = new([CreateServerConfig("files")]);
        await using StdioMcpToolClient client = new(registry);
        await using OperationRuntime runtime = new(new SystemOperationClock());
        AgentTaskRunner runner = new(runtime, mcpToolClient: client);

        AgentTaskRequest request = new(
            CorrelationId.New(),
            "Call unverified MCP tool",
            [
                AgentPlanStep.FromMcpTool(new McpToolCall(
                    "files",
                    "unverified_ok",
                    "{}",
                    AgentActionRisk.LocalMutating,
                    "Unverified call"))
            ]);

        AgentTaskReport report = await runner.ExecuteAsync(request, CancellationToken.None);

        Assert.AreEqual(OperationOutcome.Indeterminate, report.Result.Outcome);
        Assert.IsTrue(report.Result.Evidence.Any(static item => item.Code == AgentLoopCode.McpVerificationMissing));
    }

    [TestMethod]
    public async Task CallToolAsyncReportsIsErrorWithDispatchFlagMatchingRisk()
    {
        McpServerRegistry registry = new([CreateServerConfig("files")]);
        await using StdioMcpToolClient client = new(registry);

        McpToolExecutionResult readOnlyError = await client.CallToolAsync(
            new McpToolCall("files", "tool_error", "{}", AgentActionRisk.LocalReadOnly, "Read error"),
            CancellationToken.None);

        Assert.IsFalse(readOnlyError.Succeeded);
        Assert.AreEqual(AgentLoopCode.McpToolFailed, readOnlyError.ErrorCode);
        Assert.IsFalse(readOnlyError.DispatchMayHaveOccurred);

        McpToolExecutionResult mutatingError = await client.CallToolAsync(
            new McpToolCall("files", "tool_error", "{}", AgentActionRisk.LocalMutating, "Mutating error"),
            CancellationToken.None);

        Assert.IsFalse(mutatingError.Succeeded);
        Assert.AreEqual(AgentLoopCode.McpToolFailed, mutatingError.ErrorCode);
        Assert.IsTrue(mutatingError.DispatchMayHaveOccurred);
    }

    [TestMethod]
    public async Task CallToolAsyncMarksDispatchMayHaveOccurredWhenServerTimesOut()
    {
        McpServerRegistry registry = new([CreateServerConfig("files", callTimeout: TimeSpan.FromSeconds(4))]);
        await using StdioMcpToolClient client = new(registry);

        McpToolExecutionResult warmup = await client.CallToolAsync(
            new McpToolCall("files", "verified_write", "{\"path\":\"warmup\"}", AgentActionRisk.LocalReadOnly, "Warm up"),
            CancellationToken.None);
        Assert.IsTrue(warmup.Succeeded);

        McpToolExecutionResult timedOut = await client.CallToolAsync(
            new McpToolCall("files", "hang", "{}", AgentActionRisk.LocalMutating, "Hanging call"),
            CancellationToken.None);

        Assert.IsFalse(timedOut.Succeeded);
        Assert.AreEqual(AgentLoopCode.Cancelled, timedOut.ErrorCode);
        Assert.IsTrue(timedOut.DispatchMayHaveOccurred);
    }

    private static McpServerConfig CreateServerConfig(string serverName, TimeSpan? callTimeout = null)
    {
        return new McpServerConfig(
            serverName,
            PowerShell,
            arguments: ["-NoProfile", "-Command", FakeMcpServerScript],
            callTimeout: callTimeout ?? TimeSpan.FromSeconds(15));
    }
}
