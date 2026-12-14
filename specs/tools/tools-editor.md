---
id: tools-editor
title: "Editor"
area: tools
version: 1
revision: 1
status: current
depends_on: [architecture]
issues: [673]
supersedes_issues: []
---

## 目的と対象範囲

エディター操作、設定、パッケージ、コンソールと C# 評価を扱う。

## 対象外

スタンドアロン Player の起動。

## 用語

評価キャッシュは同一ドメインで再利用するコンパイル結果。

## 振る舞い

| Tool                      | Description                 |
| ------------------------- | --------------------------- |
| `clear_console`           | Clear the Console window    |
| `clear_logs`              | Clear editor logs           |
| `read_console`            | Read Console output         |
| `manage_layers`           | Manage layers               |
| `quit_editor`             | Quit Unity Editor           |
| `manage_selection`        | Manage editor selection     |
| `manage_tags`             | Manage tags                 |
| `manage_tools`            | Manage editor tools         |
| `manage_windows`          | Manage editor windows       |
| `execute_menu_item`       | Execute a menu item         |
| `eval_csharp`             | Evaluate synchronous C#     |
| `get_eval_status`         | Query evaluation result     |
| `get_eval_stats`          | Query eval domain counters  |
| `package_manager`         | Manage UPM / asset packages |
| `registry_config`         | Configure scoped registries |
| `get_editor_info`         | Get editor version info     |
| `get_editor_state`        | Get editor state            |
| `get_project_setting`     | Get a project setting       |
| `set_project_setting`     | Set a project setting       |
| `get_project_settings`    | Get project settings        |
| `get_package_setting`     | Get a package setting       |
| `set_package_setting`     | Set a package setting       |
| `update_project_settings` | Update project settings     |

## 機能要件

- **FR-001**: 「振る舞い」表の各ツールを `Editor` カテゴリで公開し、記載した操作を提供する。
- **FR-002**: `manage_layers` の add は `layerName`、`package_manager` の search は keyword を必要とする。`execute_menu_item` の `get_available_menus` は `menuPath` なしで実行できる。

### 契約の詳細

`eval_csharp` reuses compilation references and compiled snippets inside one
Editor domain: repeating identical `code` costs about one ordinary command
(p50 14–25 ms with the Editor frontmost), new source adds one compile, and the
first call after a Domain Reload is the slowest. `get_eval_stats`
(`unity-cli editor eval-stats`) shows the domain's loaded-assembly, cache and
memory counters. Details and the latency budget:
[`editor-eval.md`](../../docs/editor-eval.md#performance-and-caching).

## 受け入れ基準

- **AC-001**: Editor 向け組み込みツールを `unity-cli tool list --category editor` で絞り込むと、「振る舞い」表の23件が重複なく一致する。
- **AC-002**: 同一ドメインで同じ code を繰り返し `eval_csharp` に渡し、`get_eval_stats` でキャッシュの再利用を確認できる。

## 非機能要件

- **NF-001**: 同一ドメインでキャッシュ済みの同じコードを再評価したとき、追加のコンパイルは0回とする。旧記録の Editor 前面時の p50 14〜25 ms は観測値として扱う。

## 依存仕様

- [architecture](../core/architecture.md) の CLI と実行先の責務分担に従う。

## 変更履歴

- v1 r1（2026-12-14、[#673](https://github.com/akiojin/unity-cli/issues/673)）旧 [Tool Catalog / Editor](https://github.com/akiojin/unity-cli/blob/85d7966ac7e320377dbe2bcadbd22925d2224b6b/docs/tools.md#L531-L593) から移行。FR-001〜002、AC-001〜002、NF-001 は転記時に付番。
