using System;
using System.Collections.Generic;
using System.Linq;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;

namespace UnityCli.Lsp.Core;

/// <summary>
/// Reports which symbols a whole-file rewrite changed, by comparing the
/// declarations of the file before and after. Name paths are the ones
/// <see cref="LspSymbolCollector"/> reports for <c>get_symbols</c>.
/// </summary>
public static class LspSymbolDiff
{
    private static readonly LspSymbolCollector Collector = new();

    /// <summary>
    /// Name paths that were added, removed, or whose declaration changed.
    /// Whitespace and comments are ignored. A type is listed only when its own
    /// declaration (modifiers, base list, attributes) changed, not when one of
    /// its members did. Added and changed symbols come first, in the order of
    /// the new text, followed by removed symbols.
    /// </summary>
    public static string[] ChangedSymbols(string originalText, string updatedText)
    {
        var before = Declarations(originalText);
        var after = Declarations(updatedText);

        var changed = new List<string>();
        foreach (var (namePath, nodes) in after)
        {
            if (!before.TryGetValue(namePath, out var previous) || !SameDeclarations(previous, nodes))
            {
                changed.Add(namePath);
            }
        }
        changed.AddRange(before.Keys.Where(namePath => !after.ContainsKey(namePath)));
        return changed.ToArray();
    }

    // Overloads share a name path, so each path maps to every declaration under it.
    private static Dictionary<string, List<SyntaxNode>> Declarations(string text)
    {
        var declarations = new Dictionary<string, List<SyntaxNode>>(StringComparer.Ordinal);
        if (string.IsNullOrWhiteSpace(text))
        {
            return declarations;
        }

        var root = CSharpSyntaxTree.ParseText(text).GetRoot();
        foreach (var (namePath, node) in Collector.CollectDeclarations(root))
        {
            if (!declarations.TryGetValue(namePath, out var nodes))
            {
                declarations[namePath] = nodes = new List<SyntaxNode>();
            }
            nodes.Add(node);
        }
        return declarations;
    }

    private static bool SameDeclarations(List<SyntaxNode> before, List<SyntaxNode> after)
    {
        if (before.Count != after.Count)
        {
            return false;
        }

        var unmatched = new List<SyntaxNode>(after);
        foreach (var node in before)
        {
            var index = unmatched.FindIndex(candidate => Equivalent(node, candidate));
            if (index < 0)
            {
                return false;
            }
            unmatched.RemoveAt(index);
        }
        return true;
    }

    private static bool Equivalent(SyntaxNode before, SyntaxNode after)
    {
        if (!SyntaxFactory.AreEquivalent(OwnDeclaration(before), OwnDeclaration(after), topLevel: false))
        {
            return false;
        }

        // A field's type and modifiers live on the declaration that holds the variable.
        return FieldDeclarationOf(before) is not { } beforeField
            || FieldDeclarationOf(after) is not { } afterField
            || SyntaxFactory.AreEquivalent(beforeField, afterField, topLevel: false);
    }

    // Members are reported under their own name paths, so they do not count as
    // a change to the type that contains them.
    private static SyntaxNode OwnDeclaration(SyntaxNode node) => node switch
    {
        ClassDeclarationSyntax type => type.WithMembers(default),
        StructDeclarationSyntax type => type.WithMembers(default),
        InterfaceDeclarationSyntax type => type.WithMembers(default),
        EnumDeclarationSyntax type => type.WithMembers(default),
        _ => node
    };

    private static SyntaxNode? FieldDeclarationOf(SyntaxNode node)
        => node is VariableDeclaratorSyntax { Parent: VariableDeclarationSyntax { Parent: BaseFieldDeclarationSyntax field } declaration }
            ? field.WithDeclaration(declaration.WithVariables(default))
            : null;
}
