using System;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Threading.Tasks;
using UnityCli.Lsp.Core;
using Xunit;

public sealed class EditServiceTests
{
    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task RenameRejectsOverloadsBeforeChangingCalls(bool apply)
    {
        var root = Directory.CreateTempSubdirectory();
        try
        {
            var file = Path.Combine(root.FullName, "Worker.cs");
            const string source = "class Worker { void Run() {} void Run(int n) {} void Use() { Run(); Run(5); } }";
            await File.WriteAllTextAsync(file, source);
            var service = new LspEditService(root.FullName, new LspFileLockProvider());
            var result = JsonSerializer.SerializeToElement(await service.RenameByNamePathAsync(
                "Worker.cs", "Worker/Run", "Step", apply));

            Assert.False(result.GetProperty("success").GetBoolean());
            Assert.Equal("ambiguous_symbol", result.GetProperty("reason").GetString());
            Assert.Empty(result.GetProperty("changedSymbols").EnumerateArray());
            Assert.Equal(source, await File.ReadAllTextAsync(file));
        }
        finally { root.Delete(true); }
    }

    [Theory]
    [InlineData("create")]
    [InlineData("write")]
    [InlineData("apply")]
    public async Task RetryingFullFileWrites_DoesNotDuplicateContent(string operation)
    {
        var root = Path.Combine(Path.GetTempPath(), "unity-cli-retry-" + Path.GetRandomFileName());
        Directory.CreateDirectory(Path.Combine(root, "Assets"));
        const string relative = "Assets/Retry.cs";
        const string text = "public class Retry { public int Value; }";
        try
        {
            if (operation != "create")
            {
                await File.WriteAllTextAsync(Path.Combine(root, relative), "public class Retry { }");
            }
            var service = new LspEditService(root, new LspFileLockProvider());
            using var files = JsonDocument.Parse(JsonSerializer.Serialize(new[] { new { relative, newText = text } }));
            for (var attempt = 0; attempt < 2; attempt++)
            {
                var result = operation switch
                {
                    "create" => await service.CreateCSharpFileAsync(relative, text, false, true, true, false),
                    "write" => await service.WriteCSharpFileAsync(relative, text, true, true, false),
                    _ => await service.ApplyCSharpEditsAsync(files.RootElement, true, true, false)
                };
                using var response = JsonDocument.Parse(JsonSerializer.Serialize(result));
                Assert.Equal(attempt == 0, response.RootElement.GetProperty("applied").GetBoolean());
                Assert.Equal(text, await File.ReadAllTextAsync(Path.Combine(root, relative)));
            }
        }
        finally
        {
            Directory.Delete(root, recursive: true);
        }
    }

    [Fact]
    public async Task WriteCSharpFileAsync_PreviewsWithoutApplying()
    {
        var root = Path.Combine(Path.GetTempPath(), "unity-cli-lsp-edit-" + Path.GetRandomFileName());
        Directory.CreateDirectory(Path.Combine(root, "Assets", "Scripts"));
        var scriptPath = Path.Combine(root, "Assets", "Scripts", "Player.cs");
        await File.WriteAllTextAsync(scriptPath, "public class Player { }");

        try
        {
            var service = new LspEditService(root, new LspFileLockProvider());
            var result = await service.WriteCSharpFileAsync(
                "Assets/Scripts/Player.cs",
                "public class Player { public int Health; }",
                validate: true,
                apply: false,
                format: false);

            var json = JsonSerializer.Serialize(result);

            Assert.Contains("\"success\":true", json);
            Assert.Contains("\"applied\":false", json);
            Assert.Equal("public class Player { }", await File.ReadAllTextAsync(scriptPath));
            Assert.Contains("Assets/Scripts/Player.cs", json);
            Assert.Contains("diffPreview", json);
        }
        finally
        {
            if (Directory.Exists(root))
            {
                Directory.Delete(root, recursive: true);
            }
        }
    }

    [Fact]
    public async Task ValidateTextEditsAsync_ReturnsSyntaxDiagnostics()
    {
        var service = new LspEditService(Path.GetTempPath(), new LspFileLockProvider());

        var result = await service.ValidateTextEditsAsync("Assets/Scripts/Broken.cs", "public class {");

        var json = JsonSerializer.Serialize(result);

        Assert.Contains("diagnostics", json);
        Assert.Contains("error", json);
    }

    [Fact]
    public async Task RenameByNamePathAsync_PreviewsTypeRenameWithoutReenteringFileLock()
    {
        var root = Path.Combine(Path.GetTempPath(), "unity-cli-lsp-rename-" + Path.GetRandomFileName());
        Directory.CreateDirectory(Path.Combine(root, "Assets", "Scripts"));
        var scriptPath = Path.Combine(root, "Assets", "Scripts", "Player.cs");
        const string original = "public class Player { public Player Clone() { return new Player(); } }";
        await File.WriteAllTextAsync(scriptPath, original);

        try
        {
            var service = new LspEditService(root, new LspFileLockProvider());
            var renameTask = service.RenameByNamePathAsync(
                "Assets/Scripts/Player.cs",
                "Player",
                "Hero",
                apply: false);

            var completed = await Task.WhenAny(renameTask, Task.Delay(TimeSpan.FromSeconds(2)));

            Assert.Same(renameTask, completed);
            var json = JsonSerializer.Serialize(await renameTask);
            Assert.Contains("\"success\":true", json);
            Assert.Contains("\"applied\":false", json);
            Assert.Contains("Hero", json);
            Assert.Equal(original, await File.ReadAllTextAsync(scriptPath));
        }
        finally
        {
            if (Directory.Exists(root))
            {
                Directory.Delete(root, recursive: true);
            }
        }
    }

    [Theory]
    [InlineData("public int a, b;", "a", "public int b;")]
    [InlineData("int a, /* keep */ b;", "a", "int /* keep */ b;")]
    [InlineData("int a = 1, b = 2, /* keep */ c = 3;", "b", "int a = 1, /* keep */ c = 3;")]
    [InlineData("int a, b, c;", "c", "int a, b;")]
    [InlineData("int a;", "a", "")]
    public async Task RemoveSymbolAsync_RemovesOnlyNamedField(string declaration, string name, string remaining)
    {
        var root = Directory.CreateTempSubdirectory().FullName;
        try
        {
            Directory.CreateDirectory(Path.Combine(root, "Assets"));
            const string relative = "Assets/Pair.cs";
            var file = Path.Combine(root, relative);
            var original = $"class Pair {{ {declaration} }}";
            var expected = $"class Pair {{ {remaining} }}";
            var symbol = $"Pair/{name}";
            await File.WriteAllTextAsync(file, original);
            var service = new LspEditService(root, new LspFileLockProvider());

            foreach (var apply in new[] { false, true })
            {
                var result = JsonSerializer.SerializeToElement(await service.RemoveSymbolAsync(
                    relative, symbol, apply, failOnRefs: true, removeEmptyFile: false));
                Assert.True(result.GetProperty("success").GetBoolean());
                Assert.Equal(apply, result.GetProperty("applied").GetBoolean());
                Assert.Equal(symbol, Assert.Single(result.GetProperty("changedSymbols").EnumerateArray()).GetString());
                Assert.Equal(apply ? expected : original, await File.ReadAllTextAsync(file));
                if (!apply)
                    Assert.Equal(expected, result.GetProperty("diffPreview")[0].GetProperty("preview").GetString());
            }
        }
        finally
        {
            Directory.Delete(root, recursive: true);
        }
    }

    [Fact]
    public async Task RemoveSymbolAsync_ChecksReferencesInSiblingInitializers()
    {
        var root = Directory.CreateTempSubdirectory().FullName;
        try
        {
            Directory.CreateDirectory(Path.Combine(root, "Assets"));
            const string relative = "Assets/Pair.cs";
            var file = Path.Combine(root, relative);
            const string original = "class Pair { const int a = 1, b = a; }";
            await File.WriteAllTextAsync(file, original);
            var service = new LspEditService(root, new LspFileLockProvider());
            var result = JsonSerializer.SerializeToElement(await service.RemoveSymbolAsync(
                relative, "Pair/a", apply: true, failOnRefs: true, removeEmptyFile: false));

            Assert.Equal("references_found", result.GetProperty("reason").GetString());
            Assert.Equal(original, await File.ReadAllTextAsync(file));
        }
        finally
        {
            Directory.Delete(root, recursive: true);
        }
    }

    [Fact]
    public async Task RemoveSymbolAsync_PreviewsWithReferenceCheckWithoutReenteringFileLock()
    {
        var root = Path.Combine(Path.GetTempPath(), "unity-cli-lsp-remove-" + Path.GetRandomFileName());
        Directory.CreateDirectory(Path.Combine(root, "Assets", "Scripts"));
        var scriptPath = Path.Combine(root, "Assets", "Scripts", "Player.cs");
        const string original = "public class Player { public void Jump() { } }";
        await File.WriteAllTextAsync(scriptPath, original);

        try
        {
            var service = new LspEditService(root, new LspFileLockProvider());
            var removeTask = service.RemoveSymbolAsync(
                "Assets/Scripts/Player.cs",
                "Player/Jump",
                apply: false,
                failOnRefs: true,
                removeEmptyFile: false);

            var completed = await Task.WhenAny(removeTask, Task.Delay(TimeSpan.FromSeconds(2)));

            Assert.Same(removeTask, completed);
            var json = JsonSerializer.Serialize(await removeTask);
            Assert.Contains("\"success\":true", json);
            Assert.Contains("\"applied\":false", json);
            Assert.Equal(original, await File.ReadAllTextAsync(scriptPath));
        }
        finally
        {
            if (Directory.Exists(root))
            {
                Directory.Delete(root, recursive: true);
            }
        }
    }

    [Theory]
    [InlineData(
        "public class Sample { public int Run(){return 1;} // 日本語の説明を保持\npublic int Next(){return 3;} }\n",
        "public class Sample { public int Run(){return 2;} // 日本語の説明を保持\npublic int Next(){return 3;} }\n")]
    [InlineData(
        "public class Sample {\r\n    // leading\r\n    public int Run()\r\n    {\r\n        return 1;\r\n    } /* tail */\r\n    public int Next() => 3;\r\n}\r\n",
        "public class Sample {\r\n    // leading\r\n    public int Run()\r\n    {return 2;} /* tail */\r\n    public int Next() => 3;\r\n}\r\n")]
    [InlineData(
        "public class Sample { public int Run() => 1; // expr\npublic int Next(){return 3;} }\n",
        "public class Sample { public int Run() {return 2;} // expr\npublic int Next(){return 3;} }\n")]
    public async Task ReplaceSymbolBodyAsync_PreservesTrailingTriviaOfReplacedBody(string original, string expected)
    {
        var root = Path.Combine(Path.GetTempPath(), "unity-cli-replace-body-" + Path.GetRandomFileName());
        Directory.CreateDirectory(Path.Combine(root, "Assets"));
        var scriptPath = Path.Combine(root, "Assets", "Sample.cs");
        await File.WriteAllBytesAsync(scriptPath, Encoding.UTF8.GetBytes(original));
        try
        {
            var service = new LspEditService(root, new LspFileLockProvider());

            var result = await service.ReplaceSymbolBodyAsync("Assets/Sample.cs", "Sample/Run", "{return 2;}", apply: true);

            using var response = JsonDocument.Parse(JsonSerializer.Serialize(result));
            Assert.True(response.RootElement.GetProperty("applied").GetBoolean());
            Assert.Equal(Encoding.UTF8.GetBytes(expected), await File.ReadAllBytesAsync(scriptPath));
        }
        finally
        {
            Directory.Delete(root, recursive: true);
        }
    }

    private const string ResultTextSource =
        "public static class ResultText\n{\n    public static string SoloBest() => \"solo\";\n    public static string VersusStats() { return \"versus\"; }\n}\n";

    private static string[] ChangedSymbolsOf(object result)
    {
        using var response = JsonDocument.Parse(JsonSerializer.Serialize(result));
        Assert.True(response.RootElement.GetProperty("success").GetBoolean());
        return response.RootElement.GetProperty("changedSymbols").EnumerateArray().Select(item => item.GetString()!).ToArray();
    }

    // #601: whole-file writes used to answer `changedSymbols: []` whatever the rewrite did.
    [Theory]
    [InlineData("write", false)]
    [InlineData("write", true)]
    [InlineData("apply", false)]
    [InlineData("apply", true)]
    public async Task WholeFileWrites_ReportChangedSymbols(string operation, bool apply)
    {
        var root = Path.Combine(Path.GetTempPath(), "unity-cli-changed-symbols-" + Path.GetRandomFileName());
        Directory.CreateDirectory(Path.Combine(root, "Assets"));
        const string relative = "Assets/ResultText.cs";
        var updated = ResultTextSource
            .Replace("SoloBest", "SoloBestRenamed")
            .Replace("return \"versus\";", "return \"vs\";")
            .Replace("\n}\n", "\n    public static string Added() => \"new\";\n}\n");
        try
        {
            await File.WriteAllTextAsync(Path.Combine(root, relative), ResultTextSource);
            var service = new LspEditService(root, new LspFileLockProvider());
            using var files = JsonDocument.Parse(JsonSerializer.Serialize(new[] { new { relative, newText = updated } }));
            var result = operation == "write"
                ? await service.WriteCSharpFileAsync(relative, updated, true, apply, false)
                : await service.ApplyCSharpEditsAsync(files.RootElement, true, apply, false);

            Assert.Equal(
                new[] { "ResultText/SoloBestRenamed", "ResultText/VersusStats", "ResultText/Added", "ResultText/SoloBest" },
                ChangedSymbolsOf(result));
        }
        finally
        {
            Directory.Delete(root, recursive: true);
        }
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task CreateCSharpFileAsync_ReportsEverySymbolOfTheNewFile(bool apply)
    {
        var root = Path.Combine(Path.GetTempPath(), "unity-cli-changed-symbols-" + Path.GetRandomFileName());
        Directory.CreateDirectory(root);
        try
        {
            var service = new LspEditService(root, new LspFileLockProvider());
            var result = await service.CreateCSharpFileAsync(
                "Assets/Fresh.cs", "public class Fresh { public void Run() { } }", false, true, apply, false);

            Assert.Equal(new[] { "Fresh", "Fresh/Run" }, ChangedSymbolsOf(result));
        }
        finally
        {
            Directory.Delete(root, recursive: true);
        }
    }

    [Fact]
    public async Task ApplyCSharpEditsAsync_ReportsChangedSymbolsOfEveryChangedFile()
    {
        var root = Path.Combine(Path.GetTempPath(), "unity-cli-changed-symbols-" + Path.GetRandomFileName());
        Directory.CreateDirectory(Path.Combine(root, "Assets"));
        try
        {
            await File.WriteAllTextAsync(Path.Combine(root, "Assets/A.cs"), "public class A { }");
            await File.WriteAllTextAsync(Path.Combine(root, "Assets/B.cs"), "public class B { public int Kept; }");
            await File.WriteAllTextAsync(Path.Combine(root, "Assets/C.cs"), "public class C { }");
            var service = new LspEditService(root, new LspFileLockProvider());
            using var files = JsonDocument.Parse(JsonSerializer.Serialize(new[]
            {
                new { relative = "Assets/A.cs", newText = "public class A { public void Run() { } }" },
                new { relative = "Assets/B.cs", newText = "public class B { public int Kept; public int Extra; }" },
                new { relative = "Assets/C.cs", newText = "public class C { }" }
            }));

            var result = await service.ApplyCSharpEditsAsync(files.RootElement, true, false, false);

            Assert.Equal(new[] { "A/Run", "B/Extra" }, ChangedSymbolsOf(result));
        }
        finally
        {
            Directory.Delete(root, recursive: true);
        }
    }

    [Fact]
    public async Task WriteCSharpFileAsync_CommentOnlyRewriteChangesNoSymbol()
    {
        var root = Path.Combine(Path.GetTempPath(), "unity-cli-changed-symbols-" + Path.GetRandomFileName());
        Directory.CreateDirectory(Path.Combine(root, "Assets"));
        const string relative = "Assets/ResultText.cs";
        try
        {
            await File.WriteAllTextAsync(Path.Combine(root, relative), ResultTextSource);
            var service = new LspEditService(root, new LspFileLockProvider());
            var result = await service.WriteCSharpFileAsync(relative, "// header\n" + ResultTextSource, true, false, false);

            Assert.Empty(ChangedSymbolsOf(result));
        }
        finally
        {
            Directory.Delete(root, recursive: true);
        }
    }
}
