using System.IO;
using System.Text.Json;
using System.Threading.Tasks;
using UnityCli.Lsp.Core;
using Xunit;

public sealed class WorkspaceSymbolServiceTests
{
    [Fact]
    public async Task SingleFileReferencePageBoundsExtractionAndKeepsUnpagedResults()
    {
        var root = Directory.CreateTempSubdirectory();
        try
        {
            var assets = root.CreateSubdirectory("Assets");
            var source = "class C { void M() {\n" + string.Concat(Enumerable.Repeat("value++;\n", 2000)) + "} }\n";
            await File.WriteAllTextAsync(Path.Combine(assets.FullName, "A#1.cs"), source);
            var service = new LspWorkspaceSymbolService(root.FullName, new LspFileLockProvider());
            var all = JsonSerializer.SerializeToElement(await service.ReferencesByNameAsync("value"));
            var page = JsonSerializer.SerializeToElement(await service.ReferencesByNameAsync("value", pageSize: 1));
            Assert.Equal(2000, all.GetArrayLength());
            Assert.Equal(2, page.GetArrayLength());
            Assert.Equal(all[0].GetRawText(), page[0].GetRawText());
            var last = JsonSerializer.SerializeToElement(await service.ReferencesByNameAsync("value",
                startAfter: "Assets/A#1.cs#1999", pageSize: 1));
            Assert.Equal(all[1999].GetRawText(), Assert.Single(last.EnumerateArray()).GetRawText());
        }
        finally { root.Delete(true); }
    }

    [Fact]
    public async Task ReferenceUtf16Context()
    {
        var root = Directory.CreateTempSubdirectory();
        try
        {
            Directory.CreateDirectory(Path.Combine(root.FullName, "Assets"));
            const string source = "class A {\n int F() { /*例😀*/ return value; }\n}";
            await File.WriteAllTextAsync(Path.Combine(root.FullName, "Assets", "A.cs"), source);
            var service = new LspWorkspaceSymbolService(root.FullName, new LspFileLockProvider());
            var hit = JsonSerializer.SerializeToElement(await service.ReferencesByNameAsync("value"))[0];
            Assert.Equal(27, hit.GetProperty("column").GetInt32());
            Assert.Equal(source, hit.GetProperty("snippet").GetString());
        }
        finally { root.Delete(true); }
    }

    [Fact]
    public async Task WorkspaceSymbolAsync_FindsMatchingSymbolsInUnityFolders()
    {
        var root = Path.Combine(Path.GetTempPath(), "unity-cli-lsp-symbols-" + Path.GetRandomFileName());
        Directory.CreateDirectory(Path.Combine(root, "Assets", "Scripts"));
        var scriptPath = Path.Combine(root, "Assets", "Scripts", "Player.cs");
        await File.WriteAllTextAsync(scriptPath, "public class Player { public void Jump() {} }");

        try
        {
            var service = new LspWorkspaceSymbolService(root, new LspFileLockProvider());
            var result = await service.WorkspaceSymbolAsync("Player");
            var json = JsonSerializer.Serialize(result);

            Assert.Contains("\"name\":\"Player\"", json);
            Assert.Contains("Assets/Scripts/Player.cs", json);
        }
        finally
        {
            if (Directory.Exists(root))
            {
                Directory.Delete(root, recursive: true);
            }
        }
    }
}
