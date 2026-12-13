using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;
using Compuse.Contracts;

namespace Compuse.AgentLoop;

public sealed record RoutineStepTemplate
{
    public RoutineStepTemplate(
        string serverName,
        string toolName,
        string argumentsJsonTemplate,
        AgentActionRisk risk,
        string summaryTemplate)
    {
        if (string.IsNullOrWhiteSpace(serverName))
        {
            throw new ArgumentException("Server name is required.", nameof(serverName));
        }

        if (string.IsNullOrWhiteSpace(toolName))
        {
            throw new ArgumentException("Tool name is required.", nameof(toolName));
        }

        if (string.IsNullOrWhiteSpace(argumentsJsonTemplate))
        {
            throw new ArgumentException("Arguments JSON template is required.", nameof(argumentsJsonTemplate));
        }

        if (!Enum.IsDefined(risk))
        {
            throw new ArgumentOutOfRangeException(nameof(risk), risk, "Action risk must be a defined value.");
        }

        if (string.IsNullOrWhiteSpace(summaryTemplate))
        {
            throw new ArgumentException("Summary template is required.", nameof(summaryTemplate));
        }

        ServerName = serverName.Trim();
        ToolName = toolName.Trim();
        ArgumentsJsonTemplate = argumentsJsonTemplate;
        Risk = risk;
        SummaryTemplate = summaryTemplate.Trim();
    }

    public string ServerName { get; }

    public string ToolName { get; }

    public string ArgumentsJsonTemplate { get; }

    public AgentActionRisk Risk { get; }

    public string SummaryTemplate { get; }
}

public sealed record RoutineDefinition
{
    public RoutineDefinition(
        string id,
        string name,
        string goalTemplate,
        IReadOnlyList<RoutineStepTemplate> steps,
        DateTimeOffset createdAtUtc,
        string? sourceCorrelationId = null)
    {
        if (string.IsNullOrWhiteSpace(id))
        {
            throw new ArgumentException("Routine id is required.", nameof(id));
        }

        if (string.IsNullOrWhiteSpace(name))
        {
            throw new ArgumentException("Routine name is required.", nameof(name));
        }

        if (string.IsNullOrWhiteSpace(goalTemplate))
        {
            throw new ArgumentException("Goal template is required.", nameof(goalTemplate));
        }

        ArgumentNullException.ThrowIfNull(steps);
        if (steps.Count == 0)
        {
            throw new ArgumentException("A routine must contain at least one step.", nameof(steps));
        }

        if (steps.Count > AgentTaskRequest.MaxAllowedSteps)
        {
            throw new ArgumentOutOfRangeException(
                nameof(steps),
                steps.Count,
                $"A routine cannot exceed {AgentTaskRequest.MaxAllowedSteps} steps.");
        }

        Id = id.Trim();
        Name = name.Trim();
        GoalTemplate = goalTemplate.Trim();
        Steps = steps.ToArray();
        CreatedAtUtc = createdAtUtc;
        SourceCorrelationId = string.IsNullOrWhiteSpace(sourceCorrelationId) ? null : sourceCorrelationId.Trim();
    }

    public string Id { get; }

    public string Name { get; }

    public string GoalTemplate { get; }

    public IReadOnlyList<RoutineStepTemplate> Steps { get; }

    public DateTimeOffset CreatedAtUtc { get; }

    public string? SourceCorrelationId { get; }
}

public static class RoutineRecorder
{
    public static RoutineDefinition RecordFromCommittedReport(
        string id,
        string name,
        AgentTaskRequest sourceRequest,
        AgentTaskReport report,
        DateTimeOffset recordedAtUtc)
    {
        ArgumentNullException.ThrowIfNull(sourceRequest);
        ArgumentNullException.ThrowIfNull(report);

        if (report.Result.Outcome != OperationOutcome.Committed)
        {
            throw new InvalidOperationException(
                $"Only committed task reports can be recorded as routines (actual outcome: {report.Result.Outcome}).");
        }

        if (report.Trace.Count != sourceRequest.Steps.Count)
        {
            throw new InvalidOperationException("Committed report trace count does not match source request step count.");
        }

        List<RoutineStepTemplate> templates = new(sourceRequest.Steps.Count);
        for (int index = 0; index < sourceRequest.Steps.Count; index++)
        {
            AgentPlanStep step = sourceRequest.Steps[index];
            VerifiedTraceEntry traceEntry = report.Trace[index];
            if (traceEntry.Outcome != OperationOutcome.Committed)
            {
                throw new InvalidOperationException($"Step {index} was not committed and cannot be recorded.");
            }

            if (step.McpTool is null)
            {
                throw new NotSupportedException(
                    $"Step {index} ({step.Summary}) is not an MCP tool step; routine recording currently supports MCP tool templates.");
            }

            templates.Add(new RoutineStepTemplate(
                step.McpTool.ServerName,
                step.McpTool.ToolName,
                step.McpTool.ArgumentsJson,
                step.Risk,
                step.Summary));
        }

        return new RoutineDefinition(
            id,
            name,
            sourceRequest.Goal,
            templates,
            recordedAtUtc,
            sourceRequest.CorrelationId.ToString());
    }
}

public static partial class RoutineCompiler
{
    public static AgentTaskRequest Compile(
        RoutineDefinition routine,
        CorrelationId correlationId,
        IReadOnlyDictionary<string, string>? parameters = null,
        DateTimeOffset? deadlineUtc = null)
    {
        ArgumentNullException.ThrowIfNull(routine);
        ArgumentNullException.ThrowIfNull(correlationId);

        IReadOnlyDictionary<string, string> lookup = parameters is null
            ? new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase)
            : new Dictionary<string, string>(parameters, StringComparer.OrdinalIgnoreCase);

        string goal = RenderTemplate(routine.GoalTemplate, lookup, jsonEscapeValues: false);
        List<AgentPlanStep> compiledSteps = new(routine.Steps.Count);

        foreach (RoutineStepTemplate template in routine.Steps)
        {
            string summary = RenderTemplate(template.SummaryTemplate, lookup, jsonEscapeValues: false);
            string argumentsJson = RenderTemplate(template.ArgumentsJsonTemplate, lookup, jsonEscapeValues: true);

            using (JsonDocument doc = JsonDocument.Parse(argumentsJson))
            {
                if (doc.RootElement.ValueKind != JsonValueKind.Object)
                {
                    throw new InvalidOperationException($"Compiled arguments for '{template.ServerName}/{template.ToolName}' must be a JSON object.");
                }
            }

            compiledSteps.Add(AgentPlanStep.FromMcpTool(new McpToolCall(
                template.ServerName,
                template.ToolName,
                argumentsJson,
                template.Risk,
                summary)));
        }

        return new AgentTaskRequest(
            correlationId,
            goal,
            compiledSteps,
            maxSteps: compiledSteps.Count,
            deadlineUtc: deadlineUtc);
    }

    private static string RenderTemplate(
        string template,
        IReadOnlyDictionary<string, string> parameters,
        bool jsonEscapeValues)
    {
        string rendered = PlaceholderPattern().Replace(template, match =>
        {
            string key = match.Groups[1].Value;
            if (!parameters.TryGetValue(key, out string? value))
            {
                throw new KeyNotFoundException($"Missing required routine parameter '{key}'.");
            }

            return jsonEscapeValues ? JsonEncodedText.Encode(value).ToString() : value;
        });

        return rendered;
    }

    [GeneratedRegex(@"\{\{([a-zA-Z0-9_.-]+)\}\}", RegexOptions.CultureInvariant)]
    private static partial Regex PlaceholderPattern();
}

public sealed class RoutineStore
{
    private static readonly JsonSerializerOptions SerializerOptions = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
        WriteIndented = true
    };

    public RoutineStore(string directoryPath)
    {
        if (string.IsNullOrWhiteSpace(directoryPath))
        {
            throw new ArgumentException("Directory path is required.", nameof(directoryPath));
        }

        DirectoryPath = Path.GetFullPath(directoryPath);
    }

    public string DirectoryPath { get; }

    public void Save(RoutineDefinition routine)
    {
        ArgumentNullException.ThrowIfNull(routine);
        _ = Directory.CreateDirectory(DirectoryPath);
        string path = GetRoutinePath(routine.Id);
        string json = JsonSerializer.Serialize(routine, SerializerOptions);
        File.WriteAllText(path, json, new UTF8Encoding(encoderShouldEmitUTF8Identifier: false));
    }

    public RoutineDefinition? Load(string routineId)
    {
        if (string.IsNullOrWhiteSpace(routineId))
        {
            throw new ArgumentException("Routine id is required.", nameof(routineId));
        }

        string path = GetRoutinePath(routineId.Trim());
        if (!File.Exists(path))
        {
            return null;
        }

        string json = File.ReadAllText(path, Encoding.UTF8);
        return JsonSerializer.Deserialize<RoutineDefinition>(json, SerializerOptions);
    }

    public IReadOnlyList<RoutineDefinition> ListAll()
    {
        if (!Directory.Exists(DirectoryPath))
        {
            return [];
        }

        List<RoutineDefinition> routines = [];
        foreach (string file in Directory.EnumerateFiles(DirectoryPath, "*.json", SearchOption.TopDirectoryOnly))
        {
            string json = File.ReadAllText(file, Encoding.UTF8);
            RoutineDefinition? routine = JsonSerializer.Deserialize<RoutineDefinition>(json, SerializerOptions);
            if (routine is not null)
            {
                routines.Add(routine);
            }
        }

        return routines.OrderBy(static item => item.Id, StringComparer.OrdinalIgnoreCase).ToArray();
    }

    private string GetRoutinePath(string routineId)
    {
        foreach (char ch in routineId)
        {
            if (!char.IsLetterOrDigit(ch) && ch != '-' && ch != '_')
            {
                throw new ArgumentException("Routine id may only contain letters, digits, '-' and '_'.", nameof(routineId));
            }
        }

        return Path.Combine(DirectoryPath, $"{routineId}.json");
    }
}
