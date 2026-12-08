using System;
using System.Collections.Generic;
using System.Linq;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp.Syntax;

namespace UnityCli.Lsp.Core;

public sealed class LspSymbolCollector
{
    public List<CodeIndexEntry> CollectEntries(SyntaxNode root, string relativePath)
    {
        var entries = new List<CodeIndexEntry>();
        CollectSymbols(root, new Stack<string>(), entries, relativePath);
        return entries;
    }

    public void CollectSymbols(SyntaxNode node, Stack<string> scope, List<CodeIndexEntry> output, string relativePath)
        => Walk(node, scope, (name, kind, declaration) =>
            LspCodeIndexModels.AddEntry(name, kind, declaration, scope, output, relativePath));

    /// <summary>
    /// The declaration node behind every symbol, keyed by the same name path
    /// that <see cref="CollectEntries"/> reports.
    /// </summary>
    public List<(string NamePath, SyntaxNode Node)> CollectDeclarations(SyntaxNode root)
    {
        var declarations = new List<(string NamePath, SyntaxNode Node)>();
        var scope = new Stack<string>();
        Walk(root, scope, (name, _, declaration) =>
        {
            if (!string.IsNullOrWhiteSpace(name))
            {
                declarations.Add((LspPathUtilities.NormalizeNamePath(string.Join('/', scope.Reverse().Append(name))), declaration));
            }
        });
        return declarations;
    }

    private static void Walk(SyntaxNode node, Stack<string> scope, Action<string, string, SyntaxNode> emit)
    {
        switch (node)
        {
            case CompilationUnitSyntax compilationUnit:
                foreach (var member in compilationUnit.Members)
                {
                    Walk(member, scope, emit);
                }
                break;
            case FileScopedNamespaceDeclarationSyntax fileNs:
                foreach (var member in fileNs.Members)
                {
                    Walk(member, scope, emit);
                }
                break;
            case NamespaceDeclarationSyntax ns:
                foreach (var member in ns.Members)
                {
                    Walk(member, scope, emit);
                }
                break;
            case ClassDeclarationSyntax cls:
                emit(cls.Identifier.ValueText, "class", cls);
                scope.Push(cls.Identifier.ValueText);
                foreach (var member in cls.Members)
                {
                    Walk(member, scope, emit);
                }
                scope.Pop();
                break;
            case StructDeclarationSyntax st:
                emit(st.Identifier.ValueText, "struct", st);
                scope.Push(st.Identifier.ValueText);
                foreach (var member in st.Members)
                {
                    Walk(member, scope, emit);
                }
                scope.Pop();
                break;
            case InterfaceDeclarationSyntax iface:
                emit(iface.Identifier.ValueText, "interface", iface);
                scope.Push(iface.Identifier.ValueText);
                foreach (var member in iface.Members)
                {
                    Walk(member, scope, emit);
                }
                scope.Pop();
                break;
            case EnumDeclarationSyntax en:
                emit(en.Identifier.ValueText, "enum", en);
                foreach (var member in en.Members)
                {
                    emit(member.Identifier.ValueText, "enumMember", member);
                }
                break;
            case MethodDeclarationSyntax method:
                emit(method.Identifier.ValueText, "method", method);
                break;
            case ConstructorDeclarationSyntax ctor:
                emit(ctor.Identifier.ValueText, "constructor", ctor);
                break;
            case PropertyDeclarationSyntax property:
                emit(property.Identifier.ValueText, "property", property);
                break;
            case EventDeclarationSyntax ev:
                emit(ev.Identifier.ValueText, "event", ev);
                break;
            case EventFieldDeclarationSyntax ef:
                foreach (var variable in ef.Declaration.Variables)
                {
                    emit(variable.Identifier.ValueText, "event", variable);
                }
                break;
            case FieldDeclarationSyntax field:
                foreach (var variable in field.Declaration.Variables)
                {
                    emit(variable.Identifier.ValueText, "field", variable);
                }
                break;
            case DelegateDeclarationSyntax del:
                emit(del.Identifier.ValueText, "delegate", del);
                break;
        }
    }
}
