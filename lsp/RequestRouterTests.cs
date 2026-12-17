using System.Text.Json;
using System.Threading.Tasks;
using UnityCli.Lsp.Core;
using Xunit;

public sealed class RequestRouterTests
{
    [Theory]
    [InlineData("textDocument/implementation")]
    [InlineData("textDocument/formatting")]
    public async Task UnsupportedDocumentMethodsReturnMethodNotFound(string method)
    {
        var router = new LspRequestRouter();
        var parameters = new {
            textDocument = new { uri = "file:///unused.cs" },
            position = new { line = 0, character = 0 },
            options = new { tabSize = 4, insertSpaces = true }
        };
        var request = JsonSerializer.SerializeToElement(new { id = "probe", method, @params = parameters });
        var reply = JsonSerializer.SerializeToElement((await router.HandleAsync(request)).Payload);
        Assert.Equal("2.0", reply.GetProperty("jsonrpc").GetString());
        Assert.Equal("probe", reply.GetProperty("id").GetString());
        Assert.False(reply.TryGetProperty("result", out _));
        var error = reply.GetProperty("error");
        Assert.Equal(-32601, error.GetProperty("code").GetInt32());
        Assert.Equal("Method not found", error.GetProperty("message").GetString());

        var notification = JsonSerializer.SerializeToElement(new { method, @params = parameters });
        Assert.False((await router.HandleAsync(notification)).HasResponse);
    }

    [Fact]
    public async Task DefinitionStillResolvesInterfaceReference()
    {
        var path = Path.GetTempFileName();
        try
        {
            await File.WriteAllTextAsync(path, "interface IFoo {}\nclass Foo : IFoo {}");
            var request = JsonSerializer.SerializeToElement(new {
                id = 1, method = "textDocument/definition",
                @params = new {
                    textDocument = new { uri = new Uri(path).AbsoluteUri },
                    position = new { line = 1, character = 12 }
                }
            });
            var response = await new LspRequestRouter().HandleAsync(request);
            var reply = JsonSerializer.SerializeToElement(response.Payload);
            var location = Assert.Single(reply.GetProperty("result").EnumerateArray());
            Assert.Equal(0, location.GetProperty("range").GetProperty("start").GetProperty("line").GetInt32());
        }
        finally { File.Delete(path); }
    }

    [Fact]
    public async Task ReferencePagesOnlyExtractRequestedMatchesAndOneLookahead()
    {
        var root = Directory.CreateTempSubdirectory();
        try
        {
            var assets = root.CreateSubdirectory("Assets");
            var source = "class C { int value; void M() {\r\n" +
                string.Concat(Enumerable.Repeat("value++;\r\n", 2000)) + "} }\r\n";
            await File.WriteAllTextAsync(Path.Combine(assets.FullName, "Skip.cs"), source);
            await File.WriteAllTextAsync(Path.Combine(assets.FullName, "TestB.cs"), source);
            await File.WriteAllTextAsync(Path.Combine(assets.FullName, "TestA.cs"), source);
            var router = new LspRequestRouter();
            await router.HandleAsync(JsonSerializer.SerializeToElement(new {
                id = 1, method = "initialize", @params = new { rootUri = new Uri(root.FullName + "/").AbsoluteUri }
            }));
            var request = JsonSerializer.SerializeToElement(new {
                id = 2, method = "unitycli/referencesByName",
                @params = new {
                    name = "value", path = "Test", pageSize = 1, maxMatchesPerFile = 3,
                    startAfter = "Assets/TestA.cs#2", snippetContext = 1
                }
            });
            var result = JsonSerializer.SerializeToElement((await router.HandleAsync(request)).Payload).GetProperty("result");
            Assert.Equal(2, result.GetArrayLength());
            Assert.Equal("Assets/TestA.cs", result[0].GetProperty("path").GetString());
            Assert.Equal(3, result[0].GetProperty("line").GetInt32());
            Assert.Equal(3, result[0].GetProperty("ordinal").GetInt32());
            Assert.Equal("value++;\nvalue++;\nvalue++;", result[0].GetProperty("snippet").GetString());
            Assert.Equal("Assets/TestB.cs", result[1].GetProperty("path").GetString());
            Assert.Equal(1, result[1].GetProperty("ordinal").GetInt32());
        }
        finally { root.Delete(true); }
    }

    [Fact]
    public async Task StdioRepliesOnceToBadRequestsAndContinues()
    {
        var start = new System.Diagnostics.ProcessStartInfo("dotnet")
        {
            RedirectStandardInput = true, RedirectStandardOutput = true,
            UseShellExecute = false, CreateNoWindow = true
        };
        start.ArgumentList.Add(Path.Combine(AppContext.BaseDirectory, "Server.dll"));
        using var server = System.Diagnostics.Process.Start(start)!;
        using var timeout = new CancellationTokenSource(TimeSpan.FromSeconds(20));
        var read = server.StandardOutput.ReadToEndAsync(timeout.Token);
        foreach (var body in new[]
        {
            """{"id":1,"method":"initialize","params":{}}""",
            """{"id":2,"method":"unitycli/referencesByName","params":{"name":"x"}}""",
            """{"id":"bad","method":"unitycli/renameByNamePath","params":{}}""",
            """{"method":"unitycli/renameByNamePath","params":{}}""",
            """{"id":4,"method":"shutdown"}""",
            """{"method":"exit"}"""
        })
        {
            await server.StandardInput.WriteAsync($"Content-Length: {body.Length}\r\n\r\n{body}");
        }
        server.StandardInput.Close();
        await server.WaitForExitAsync(timeout.Token);
        var messages = (await read).Split("Content-Length:", StringSplitOptions.RemoveEmptyEntries)
            .Select(frame => JsonSerializer.Deserialize<JsonElement>(frame.Split("\r\n\r\n")[1])).ToArray();
        Assert.Equal(4, messages.Length);
        var bad = Assert.Single(messages.Where(m => m.GetProperty("id").ToString() == "bad"));
        Assert.Equal(-32602, bad.GetProperty("error").GetProperty("code").GetInt32());
        Assert.Equal(4, messages.Last().GetProperty("id").GetInt32());
    }

    [Theory]
    [InlineData("workspace/symbol", "query")]
    [InlineData("unitycli/referencesByName", "name")]
    public async Task SymbolQueries_RespectAssetsScopeBeforeScanningPackages(string method, string key)
    {
        var root = Path.Combine(Path.GetTempPath(), "lsp scope 日本語 #%-" + Path.GetRandomFileName());
        Directory.CreateDirectory(Path.Combine(root, "Assets"));
        Directory.CreateDirectory(Path.Combine(root, "Packages"));
        File.WriteAllText(Path.Combine(root, "Assets", "Asset.cs"), "class ScopeProbe {}");
        File.WriteAllText(Path.Combine(root, "Packages", "Package.cs"), "class ScopeProbe {}");
        try
        {
            var router = new LspRequestRouter();
            using var init = JsonDocument.Parse(JsonSerializer.Serialize(new {
                id = 1, method = "initialize", @params = new { rootUri = new System.Uri(root + "/").AbsoluteUri }
            }));
            await router.HandleAsync(init.RootElement);
            using var request = JsonDocument.Parse(JsonSerializer.Serialize(new {
                id = 2, method, @params = new System.Collections.Generic.Dictionary<string, string> {
                    [key] = "ScopeProbe", ["scope"] = "assets"
                }
            }));
            var response = await router.HandleAsync(request.RootElement);
            var json = JsonSerializer.Serialize(response.Payload);
            Assert.Contains("Asset.cs", json);
            Assert.DoesNotContain("Package.cs", json);
            if (method == "workspace/symbol")
            {
                using var payload = JsonDocument.Parse(json);
                var symbol = Assert.Single(payload.RootElement.GetProperty("result").EnumerateArray());
                var uri = symbol.GetProperty("location").GetProperty("uri").GetString();
                Assert.Equal(new System.Uri(Path.Combine(root, "Assets", "Asset.cs")).AbsoluteUri, uri);
                using var documentRequest = JsonDocument.Parse(JsonSerializer.Serialize(new {
                    id = 3, method = "textDocument/documentSymbol",
                    @params = new { textDocument = new { uri } }
                }));
                var documentResponse = await router.HandleAsync(documentRequest.RootElement);
                Assert.Contains("ScopeProbe", JsonSerializer.Serialize(documentResponse.Payload));
            }
        }
        finally { Directory.Delete(root, recursive: true); }
    }

    [Fact]
    public async Task HandleAsync_Ping_ReturnsJsonRpcResponsePayload()
    {
        var router = new LspRequestRouter();
        using var doc = JsonDocument.Parse("""{"jsonrpc":"2.0","id":7,"method":"unitycli/ping"}""");

        var result = await router.HandleAsync(doc.RootElement);
        var json = JsonSerializer.Serialize(result.Payload);

        Assert.True(result.HasResponse);
        Assert.False(result.ShouldExit);
        Assert.Contains("\"id\":7", json);
        Assert.Contains("\"ok\":true", json);
        Assert.Contains("\"fileUriEncoding\":true", json);
    }

    [Fact]
    public async Task HandleAsync_Exit_ReturnsNoResponseAndSignalsExit()
    {
        var router = new LspRequestRouter();
        using var doc = JsonDocument.Parse("""{"jsonrpc":"2.0","method":"exit"}""");

        var result = await router.HandleAsync(doc.RootElement);

        Assert.False(result.HasResponse);
        Assert.True(result.ShouldExit);
    }
}
