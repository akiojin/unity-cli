using UnityCli.Lsp.Core;
using Xunit;

public sealed class SymbolDiffTests
{
    private const string Original = """
namespace Game
{
    public class Player
    {
        public int Health = 10, Mana;
        public int Level { get; set; }
        public void Jump() { }
        public void Move(int x) { }
        public void Move(int x, int y) { }
    }

    public enum Mode { Solo, Versus }
}
""";

    [Fact]
    public void IdenticalText_ReportsNothing()
        => Assert.Empty(LspSymbolDiff.ChangedSymbols(Original, Original));

    [Fact]
    public void WhitespaceAndCommentChanges_ReportNothing()
    {
        var updated = Original
            .Replace("public void Jump() { }", "// jumps\n        public void Jump()\n        {\n        }");
        Assert.Empty(LspSymbolDiff.ChangedSymbols(Original, updated));
    }

    [Fact]
    public void BodyChange_ReportsOnlyThatMember()
    {
        var updated = Original.Replace("public void Jump() { }", "public void Jump() { Level++; }");
        Assert.Equal(new[] { "Player/Jump" }, LspSymbolDiff.ChangedSymbols(Original, updated));
    }

    [Fact]
    public void AddedMember_IsReportedWithoutItsContainer()
    {
        var updated = Original.Replace("public void Jump() { }", "public void Jump() { }\n        public void Land() { }");
        Assert.Equal(new[] { "Player/Land" }, LspSymbolDiff.ChangedSymbols(Original, updated));
    }

    [Fact]
    public void RenamedMember_ReportsNewNameThenOldName()
    {
        var updated = Original.Replace("Jump()", "Leap()");
        Assert.Equal(new[] { "Player/Leap", "Player/Jump" }, LspSymbolDiff.ChangedSymbols(Original, updated));
    }

    [Fact]
    public void ChangedOverload_ReportsTheSharedNamePathOnce()
    {
        var updated = Original.Replace("public void Move(int x, int y) { }", "public void Move(int x, int y) { Level = x + y; }");
        Assert.Equal(new[] { "Player/Move" }, LspSymbolDiff.ChangedSymbols(Original, updated));
    }

    [Fact]
    public void RemovedOverload_ReportsTheSharedNamePath()
    {
        var updated = Original.Replace("public void Move(int x) { }", "");
        Assert.Equal(new[] { "Player/Move" }, LspSymbolDiff.ChangedSymbols(Original, updated));
    }

    [Fact]
    public void TypeDeclarationChange_ReportsTheTypeNotItsMembers()
    {
        var updated = Original.Replace("public class Player", "public sealed class Player");
        Assert.Equal(new[] { "Player" }, LspSymbolDiff.ChangedSymbols(Original, updated));
    }

    [Fact]
    public void FieldInitializerChange_ReportsOnlyThatVariable()
    {
        var updated = Original.Replace("Health = 10", "Health = 20");
        Assert.Equal(new[] { "Player/Health" }, LspSymbolDiff.ChangedSymbols(Original, updated));
    }

    [Fact]
    public void FieldTypeChange_ReportsEveryVariableOfTheDeclaration()
    {
        var updated = Original.Replace("public int Health", "public long Health");
        Assert.Equal(new[] { "Player/Health", "Player/Mana" }, LspSymbolDiff.ChangedSymbols(Original, updated));
    }

    [Fact]
    public void EnumMemberAdded_ReportsTheMemberNotTheEnum()
    {
        var updated = Original.Replace("Solo, Versus", "Solo, Versus, Coop");
        Assert.Equal(new[] { "Coop" }, LspSymbolDiff.ChangedSymbols(Original, updated));
    }

    [Fact]
    public void NewFile_ReportsEverySymbol()
        => Assert.Equal(
            new[] { "Fresh", "Fresh/Run" },
            LspSymbolDiff.ChangedSymbols(string.Empty, "public class Fresh { public void Run() { } }"));

    [Fact]
    public void RemovedType_ReportsTheTypeAndItsMembers()
        => Assert.Equal(
            new[] { "Fresh", "Fresh/Run" },
            LspSymbolDiff.ChangedSymbols("public class Fresh { public void Run() { } }", "// empty"));
}
