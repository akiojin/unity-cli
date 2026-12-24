using System.Text.Json;
using UnityCli.Lsp.Core;
using Xunit;

public sealed class RemovalReferenceTests
{
    [Theory]
    [InlineData("Used.Work()", "references_found")]
    [InlineData("Other.Work()", "preview_only")]
    [InlineData("Unknown.Work()", "reference_check_incomplete")]
    [InlineData(null, "reference_check_incomplete")]
    public async Task RemoveChecksWorkspaceReferences(string? call, string reason)
    {
        var root = Directory.CreateTempSubdirectory();
        try
        {
            var assets = root.CreateSubdirectory("Assets");
            var file = Path.Combine(assets.FullName, "Used.cs");
            const string source = "class Used { public static void Work() {} }";
            await File.WriteAllTextAsync(file, source);
            var caller = Path.Combine(assets.FullName, "Caller.cs");
            await File.WriteAllTextAsync(caller,
                $"class Other {{ public static void Work() {{}} }} class Caller {{ void Call() {{ {call}; }} }}");
            using var locked = call == null ? File.Open(caller, FileMode.Open, FileAccess.ReadWrite, FileShare.None) : null;
            var service = new LspEditService(root.FullName, new LspFileLockProvider());
            var result = JsonSerializer.SerializeToElement(await service.RemoveSymbolAsync(
                "Assets/Used.cs", "Used/Work", apply: reason != "preview_only", failOnRefs: true, removeEmptyFile: false));

            Assert.Equal(source, await File.ReadAllTextAsync(file));
            Assert.Equal(reason, result.GetProperty("reason").GetString());
            if (reason != "preview_only")
                Assert.Equal("Assets/Caller.cs", result.GetProperty("diagnostics")[0].GetProperty("path").GetString());
        }
        finally { root.Delete(true); }
    }
}
