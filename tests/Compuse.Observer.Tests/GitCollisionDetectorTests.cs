namespace Compuse.Observer.Tests;

[TestClass]
public sealed class GitCollisionDetectorTests
{
    [TestMethod]
    public void DetectFileOverlapsFlagsSharedDirtyFilesAcrossWorktrees()
    {
        DateTimeOffset now = new(2026, 12, 13, 18, 0, 0, TimeSpan.Zero);
        GitWorktreeState[] worktrees =
        [
            new(@"C:\repos\app-main", "main", ["src/AgentTaskRunner.cs", "README.md"]),
            new(@"C:\repos\app-wt-codex", "fix/mcp", [@"src\AgentTaskRunner.cs", "tests/McpTests.cs"])
        ];

        IReadOnlyList<CompanionWarning> warnings = GitCollisionDetector.DetectFileOverlaps(worktrees, now);

        Assert.AreEqual(1, warnings.Count);
        Assert.AreEqual(CompanionWarningKind.WorkspaceCollision, warnings[0].Kind);
        Assert.AreEqual("src/AgentTaskRunner.cs", warnings[0].Subject);
        Assert.IsTrue(warnings[0].Detail.Contains("fix/mcp", StringComparison.Ordinal));
    }

    [TestMethod]
    public void DetectFileOverlapsReturnsEmptyWhenEditsAreDisjoint()
    {
        DateTimeOffset now = DateTimeOffset.UtcNow;
        GitWorktreeState[] worktrees =
        [
            new(@"C:\repos\app-a", "feat-a", ["src/A.cs"]),
            new(@"C:\repos\app-b", "feat-b", ["src/B.cs"])
        ];

        Assert.AreEqual(0, GitCollisionDetector.DetectFileOverlaps(worktrees, now).Count);
    }
}
