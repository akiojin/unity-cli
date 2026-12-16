---
id: tools-code-lsp
title: "Code / LSP"
area: tools
version: 1
revision: 1
status: current
depends_on: [architecture]
issues: [673]
supersedes_issues: []
---

## 目的と対象範囲

C# の検索、編集、コンパイル状態確認とホットリロードを扱う。

## 対象外

Unity 参照ソースのキャッシュ管理。

## 用語

changedSymbols は変更された宣言の名前パス一覧。

## 振る舞い

| Tool                    | Description                      |
| ----------------------- | -------------------------------- |
| `get_compilation_state` | Get C# compilation state         |
| `hot_reload_status`     | Inspect hot reload preview state |
| `hot_reload`            | Preview methods or recover Play  |
| `read`                  | Read a C# source file            |
| `find_refs`             | Find symbol references           |
| `search`                | Search code by pattern           |
| `find_symbol`           | Find symbol definitions          |
| `get_symbols`           | Get symbols in a file            |
| `build_index`           | Build code search index          |
| `update_index`          | Update code search index         |
| `get_index_status`      | Get code search index status     |
| `rename_symbol`         | Rename a C# symbol               |
| `replace_symbol_body`   | Replace a C# symbol body         |
| `insert_before_symbol`  | Insert C# source before a symbol |
| `insert_after_symbol`   | Insert C# source after a symbol  |
| `remove_symbol`         | Remove a C# symbol               |
| `validate_text_edits`   | Validate C# text edits           |
| `write_csharp_file`     | Write a complete C# source file  |
| `create_csharp_file`    | Create a new C# source file      |
| `apply_csharp_edits`    | Apply structured C# source edits |
| `create_class`          | Create a C# class                |

## 機能要件

- **FR-001**: 「振る舞い」表の各ツールを `Code / LSP` カテゴリで公開し、記載した操作を提供する。
- **FR-002**: シンボル編集とファイル全体の変更結果を区別する。`find_refs` の行と UTF-16 列は1始まりで前後の行数は既定1、範囲0〜20とする。
  - `backend=index` では構築済みの索引が必要。索引のファイル一覧を検索範囲で絞り、各ファイルの現在の内容を読む。新規ファイルは `update_index` または `build_index` で登録する。削除済みのファイルはスキップする。
  - `backend=lsp` は事前の索引構築を必要としない。サーバーはパスとカーソルで絞り込み、ページ件数に続きの判定用の1件を加えた数まで抜粋する。CLI はバイト上限も適用し、最後に返した参照の位置をカーソルにする。

### 契約の詳細

The C# write tools keep the file encoding of an existing file: its byte order
mark (present or absent) and, when the file uses a single newline convention
(LF or CRLF), that convention for the whole saved text. New files from
`create_csharp_file` and `create_class` are UTF-8 without a BOM and keep the
newlines of the given text.

Every C# write tool returns `changedSymbols`, a list of slash-separated name
paths in the form `get_symbols` reports (`ResultText/SoloBest`). The
symbol-scoped tools (`rename_symbol`, `replace_symbol_body`,
`insert_before_symbol`, `insert_after_symbol`, `remove_symbol`) report the
symbol they targeted; `rename_symbol` reports the new name. The whole-file
tools (`write_csharp_file`, `create_csharp_file`, `apply_csharp_edits`) compare
the declarations of each file before and after, in previews (`apply: false`) as
well, and report the symbols that were added, removed, or changed. A rename
done through a whole-file write appears as the new name path and the old one. A
type is listed only when its own declaration changed (modifiers, base list,
attributes), not when one of its members did. Whitespace-only and comment-only
rewrites change `changedFiles` but leave `changedSymbols` empty. Overloads
share one name path.

`hot_reload` changes the body of existing methods while Play Mode keeps running
(scene, objects and field values are preserved; the `.cs` file on disk is not
modified). Prerequisites: the optional FastScriptReload 1.8.0 package installed
in the project with its auto and on-demand reload disabled, and a Mono Editor
(Unity 2022.3+) on x64 or Apple Silicon macOS. `hot_reload_status` returns
`supported`, `code` (`HOT_RELOAD_PACKAGE_MISSING`,
`HOT_RELOAD_PLATFORM_UNSUPPORTED`) and the verified `appliedRevision`. Flow:
`begin` with the script path, `apply` with the complete candidate source and
the last `appliedRevision`, `recover` to stop Play and recompile.

コンパイル状態とホットリロードを除く表内の18件は Unity Editor への TCP 接続を必要としない。

## 受け入れ基準

- **AC-001**: Editor 向け組み込みツールを `unity-cli tool list --category code-lsp` で絞り込むと、「振る舞い」表の21件が重複なく一致する。
- **AC-002**: 既存の C# ファイルをコメントだけ変更して書き戻すと、`changedFiles` に対象が含まれ `changedSymbols` は空になる。

## 非機能要件

- **NF-001**: BOM の有無と改行形式が一定の既存ファイルを更新したとき、BOM の有無の変化と LF・CRLF の意図しない変換は各0件とする。

## 依存仕様

- [architecture](../core/architecture.md) の CLI と実行先の責務分担に従う。

## 変更履歴

- v1 r1（2026-12-14、[#673](https://github.com/akiojin/unity-cli/issues/673)）旧 [Tool Catalog / Code / LSP](https://github.com/akiojin/unity-cli/blob/85d7966ac7e320377dbe2bcadbd22925d2224b6b/docs/tools.md#L347-L371) から移行。FR-001〜002、AC-001〜002、NF-001 は転記時に付番。
