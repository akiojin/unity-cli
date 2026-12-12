using System.Text.Json;
using UnityCli.Lsp.Core;
using Xunit;

public sealed class SymbolSyntaxTests
{
    [Theory]
    [InlineData("return;", false, false)]
    [InlineData("{ int a = ; }", false, false)]
    [InlineData("???", true, false)]
    [InlineData("int x = ;", true, false)]
    [InlineData("{ return; }", false, true)]
    [InlineData("int x;", true, true)]
    public async Task ValidatesEditsIndependentlyOfExistingErrors(string input, bool insert, bool valid)
    {
        var root = Directory.CreateTempSubdirectory();
        try
        {
            var path = Path.Combine(root.FullName, "A.cs");
            const string original = "class A { void Go() { Old(); } int broken = ; }";
            await File.WriteAllTextAsync(path, original);
            var service = new LspEditService(root.FullName, new LspFileLockProvider());
            foreach (var apply in new[] { false, true })
            {
                var result = JsonSerializer.SerializeToElement(insert
                    ? await service.InsertAroundSymbolAsync("A.cs", "A/Go", input, true, apply)
                    : await service.ReplaceSymbolBodyAsync("A.cs", "A/Go", input, apply));
                Assert.Equal(valid, result.GetProperty("success").GetBoolean());
                if (!valid)
                {
                    Assert.Equal("validation_failed", result.GetProperty("reason").GetString());
                    Assert.NotEmpty(result.GetProperty("diagnostics").EnumerateArray());
                }
                if (valid && apply) Assert.Contains(input, await File.ReadAllTextAsync(path));
                else Assert.Equal(original, await File.ReadAllTextAsync(path));
            }
        }
        finally { root.Delete(true); }
    }
}
