using System.Diagnostics;

namespace Compuse.Observer;

public sealed record GitWorktreeState(
    string WorktreePath,
    string BranchName,
    IReadOnlyList<string> ModifiedFiles);

public static class GitCollisionDetector
{
    public static IReadOnlyList<CompanionWarning> DetectFileOverlaps(
        IReadOnlyList<GitWorktreeState> worktrees,
        DateTimeOffset nowUtc)
    {
        ArgumentNullException.ThrowIfNull(worktrees);
        if (worktrees.Count < 2)
        {
            return [];
        }

        Dictionary<string, List<GitWorktreeState>> byFile = new(StringComparer.OrdinalIgnoreCase);
        foreach (GitWorktreeState worktree in worktrees)
        {
            foreach (string rawFile in worktree.ModifiedFiles)
            {
                string normalized = rawFile.Replace('\\', '/').Trim();
                if (normalized.Length == 0)
                {
                    continue;
                }

                if (!byFile.TryGetValue(normalized, out List<GitWorktreeState>? list))
                {
                    list = [];
                    byFile[normalized] = list;
                }

                if (!list.Any(existing => string.Equals(existing.WorktreePath, worktree.WorktreePath, StringComparison.OrdinalIgnoreCase)))
                {
                    list.Add(worktree);
                }
            }
        }

        List<CompanionWarning> warnings = [];
        foreach (KeyValuePair<string, List<GitWorktreeState>> pair in byFile.OrderBy(static p => p.Key, StringComparer.OrdinalIgnoreCase))
        {
            if (pair.Value.Count >= 2)
            {
                string branches = string.Join(
                    ", ",
                    pair.Value.Select(static wt => $"{wt.BranchName} ({Path.GetFileName(wt.WorktreePath.TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar))})"));
                warnings.Add(new CompanionWarning(
                    CompanionWarningKind.WorkspaceCollision,
                    pair.Key,
                    $"File '{pair.Key}' has concurrent uncommitted edits across {pair.Value.Count} worktrees: {branches}.",
                    nowUtc));
            }
        }

        return warnings;
    }

    public static IReadOnlyList<GitWorktreeState> InspectRepositoryWorktrees(string repoRootPath)
    {
        if (string.IsNullOrWhiteSpace(repoRootPath) || !Directory.Exists(repoRootPath))
        {
            return [];
        }

        string? output = TryRunGit(repoRootPath, ["worktree", "list", "--porcelain"]);
        if (string.IsNullOrWhiteSpace(output))
        {
            return [];
        }

        List<GitWorktreeState> results = [];
        string? currentPath = null;
        string currentBranch = "detached";

        foreach (string rawLine in output.Split('\n'))
        {
            string line = rawLine.Trim();
            if (line.Length == 0)
            {
                if (currentPath is not null)
                {
                    results.Add(new GitWorktreeState(currentPath, currentBranch, ReadModifiedFiles(currentPath)));
                    currentPath = null;
                    currentBranch = "detached";
                }

                continue;
            }

            if (line.StartsWith("worktree ", StringComparison.Ordinal))
            {
                currentPath = line["worktree ".Length..].Trim();
            }
            else if (line.StartsWith("branch ", StringComparison.Ordinal))
            {
                string fullRef = line["branch ".Length..].Trim();
                currentBranch = fullRef.StartsWith("refs/heads/", StringComparison.Ordinal)
                    ? fullRef["refs/heads/".Length..]
                    : fullRef;
            }
        }

        if (currentPath is not null)
        {
            results.Add(new GitWorktreeState(currentPath, currentBranch, ReadModifiedFiles(currentPath)));
        }

        return results;
    }

    private static string[] ReadModifiedFiles(string worktreePath)
    {
        string? status = TryRunGit(worktreePath, ["status", "--porcelain"]);
        if (string.IsNullOrWhiteSpace(status))
        {
            return [];
        }

        List<string> files = [];
        foreach (string rawLine in status.Split('\n'))
        {
            if (rawLine.Length < 4)
            {
                continue;
            }

            string path = rawLine[3..].Trim();
            int renameArrow = path.IndexOf(" -> ", StringComparison.Ordinal);
            if (renameArrow >= 0)
            {
                path = path[(renameArrow + 4)..].Trim();
            }

            if (path.Length > 0)
            {
                files.Add(path.Trim('"'));
            }
        }

        return files.ToArray();
    }

    private static string? TryRunGit(string workingDirectory, IReadOnlyList<string> arguments)
    {
        try
        {
            ProcessStartInfo startInfo = new()
            {
                FileName = "git",
                WorkingDirectory = workingDirectory,
                UseShellExecute = false,
                RedirectStandardOutput = true,
                RedirectStandardError = true,
                CreateNoWindow = true
            };
            foreach (string arg in arguments)
            {
                startInfo.ArgumentList.Add(arg);
            }

            using Process? process = Process.Start(startInfo);
            if (process is null)
            {
                return null;
            }

            string stdout = process.StandardOutput.ReadToEnd();
            if (!process.WaitForExit(5000) || process.ExitCode != 0)
            {
                try
                {
                    if (!process.HasExited)
                    {
                        process.Kill(entireProcessTree: true);
                    }
                }
                catch (Exception)
                {
                }

                return null;
            }

            return stdout;
        }
        catch (Exception)
        {
            return null;
        }
    }
}
