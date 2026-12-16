using System.Text;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis;

namespace UnityCli.Lsp.Core;

[System.Diagnostics.CodeAnalysis.ExcludeFromCodeCoverage]
public sealed class LspWorkspaceSymbolService
{
    private readonly string _rootDir;
    private readonly LspFileLockProvider _fileLocks;
    private readonly LspSymbolCollector _symbolCollector = new();

    public LspWorkspaceSymbolService(string rootDir, LspFileLockProvider fileLocks)
    {
        _rootDir = rootDir;
        _fileLocks = fileLocks;
    }

    public async Task<object> DocumentSymbolsAsync(string path)
    {
        try
        {
            using var handle = await _fileLocks.AcquireAsync(path);
            var text = await File.ReadAllTextAsync(path);
            var tree = CSharpSyntaxTree.ParseText(text);
            var root = await tree.GetRootAsync();
            var relative = LspPathUtilities.ToRel(path, _rootDir);
            return _symbolCollector.CollectEntries(root, relative).Select(LspCodeIndexModels.MakeSym).ToArray();
        }
        catch
        {
            return Array.Empty<object>();
        }
    }

    public async Task<object> WorkspaceSymbolAsync(string query, string scope = "all")
    {
        if (string.IsNullOrWhiteSpace(query))
        {
            return Array.Empty<object>();
        }

        var results = new List<object>();
        foreach (var file in LspWorkspaceUtilities.EnumerateUnityCsFiles(_rootDir, scope))
        {
            try
            {
                using var handle = await _fileLocks.AcquireAsync(file);
                var text = await File.ReadAllTextAsync(file);
                var tree = CSharpSyntaxTree.ParseText(text);
                var root = await tree.GetRootAsync();
                foreach (var entry in _symbolCollector.CollectEntries(root, LspPathUtilities.ToRel(file, _rootDir)))
                {
                    if (LspCodeIndexModels.SymbolKindCode(entry.Kind) == 0 || string.IsNullOrEmpty(entry.Name))
                    {
                        continue;
                    }

                    if (entry.Name.IndexOf(query, StringComparison.OrdinalIgnoreCase) < 0)
                    {
                        continue;
                    }

                    var start = new { line = Math.Max(entry.Line - 1, 0), character = Math.Max(entry.Column - 1, 0) };
                    var end = start;
                    results.Add(new
                    {
                        name = entry.Name,
                        kind = LspCodeIndexModels.SymbolKindCode(entry.Kind),
                        kindName = entry.Kind,
                        namePath = LspPathUtilities.NormalizeNamePath(entry.NamePath),
                        containerName = LspPathUtilities.ContainerName(entry.NamePath),
                        location = new { uri = LspPathUtilities.Path2Uri(file), range = new { start, end } }
                    });
                }
            }
            catch
            {
            }
        }

        return results;
    }

    public async Task<object> ReferencesByNameAsync(string name, string scope = "all", int context = 1,
        string? pathFilter = null, string? startAfter = null, int? pageSize = null,
        int maxMatchesPerFile = int.MaxValue)
    {
        if (string.IsNullOrWhiteSpace(name))
        {
            return Array.Empty<object>();
        }

        // Match Rust's UTF-8 path order, including non-BMP filenames and '#' in paths.
        var offset = int.MaxValue;
        var split = startAfter?.LastIndexOf('#') ?? -1;
        if (startAfter != null && split >= 0 && uint.TryParse(startAfter.AsSpan(split + 1), out var count))
        {
            offset = (int)Math.Min(count, int.MaxValue);
            startAfter = startAfter[..split];
        }
        var cursor = Encoding.UTF8.GetBytes(startAfter ?? "");
        var files = LspWorkspaceUtilities.EnumerateUnityCsFiles(_rootDir, scope)
            .Select(file => (file, path: LspPathUtilities.ToRel(file, _rootDir)))
            .Where(f => pathFilter == null || f.path.Contains(pathFilter, StringComparison.Ordinal))
            .Select(f => (f.file, f.path, key: Encoding.UTF8.GetBytes(f.path)))
            .OrderBy(f => f.key, Comparer<byte[]>.Create((a, b) => a.AsSpan().SequenceCompareTo(b)));
        var list = new List<object>();
        foreach (var (file, path, key) in files)
        {
            var order = key.AsSpan().SequenceCompareTo(cursor);
            if (order < 0 || (order == 0 && offset >= maxMatchesPerFile)) continue;
            var skip = order == 0 ? offset : 0;
            try
            {
                using var handle = await _fileLocks.AcquireAsync(file);
                var text = await File.ReadAllTextAsync(file);
                var tree = CSharpSyntaxTree.ParseText(text);
                var root = await tree.GetRootAsync();
                var lines = tree.GetText().Lines;
                var lastLine = lines.Count - 1;
                if (lines[lastLine].Start == text.Length) lastLine--;
                var ordinal = 0;
                foreach (var id in root.DescendantTokens().Where(token => token.IsKind(SyntaxKind.IdentifierToken) && token.ValueText == name))
                {
                    if (++ordinal <= skip) continue;
                    var position = lines.GetLinePosition(id.SpanStart);
                    var lineIdx = position.Line;
                    var start = lines[Math.Max(0, lineIdx - context)].Start;
                    var end = lines[Math.Min(lastLine, lineIdx + context)].End;
                    var snippet = text[start..end].ReplaceLineEndings("\n");
                    var snippetTruncated = snippet.EnumerateRunes().Take(401).Count() > 400;
                    if (snippetTruncated)
                        snippet = string.Concat(snippet.EnumerateRunes().Take(400)) + "...";
                    list.Add(new { path, line = lineIdx + 1, column = position.Character + 1, snippet, snippetTruncated, ordinal });
                    // The client needs one more match to distinguish a full page from the last page.
                    if (list.Count > pageSize) return list;
                    if (ordinal >= maxMatchesPerFile) break;
                }
            }
            catch
            {
            }
        }

        return list;
    }
}
