---
id: tools-editor
title: "Editor"
area: tools
version: 3
revision: 1
status: current
depends_on: [architecture, tools-system]
issues: [673, 692, 694]
supersedes_issues: []
---

## 目的と対象範囲

エディター操作、設定、パッケージ、コンソールと C# 評価を扱う。

## 対象外

スタンドアロン Player の起動。

## 用語

- **評価キャッシュ**は同一ドメインで再利用するコンパイル結果。
- **暗黙の using** は評価コードに自動で付ける `System`、`UnityEngine`、`UnityEditor` の名前空間と、`Object`、`Random` を `UnityEngine` の型に結び付ける別名。
- **評価結果**は `eval_csharp` と `get_eval_status` が返す `requestId`、`state`、`value`、`logs`、`diagnostics`、`exception` の組。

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
- **FR-003**: `eval_csharp` と `get_eval_status` の評価結果は、`state` が `completed` と `running` のときだけ成功とする。それ以外は `success: false` とし、次節の表のコードと終了コードを返す。Editor が応答したことだけでは成功としない。
- **FR-004**: 失敗でも評価結果を `data` に変更せず残す。`errors[0].message` には、コンパイルエラーなら最初のエラー診断の ID・行・列・本文を、それ以外は例外のメッセージを含める。
- **FR-005**: `get_eval_status` で保存済みの失敗を取得したときは、元の評価と同じコードと終了コードを返す。
- **FR-006**: 判定は単発の実行、`batch`、MCP で同じとする。`batch` では失敗した評価の項目を `ok: false` とし、他の項目の結果を残す。
- **FR-007**: `eval_csharp` の `statements` は、コードの先頭に連続する using ディレクティブを受け付け、評価コード全体に適用する。名前空間、`using static`、別名の3形式を対象とする。前後の空白とコメントは許す。判定には C# の構文木を使い、文字列の一致では判定しない。
- **FR-008**: `using var x = …;` と `using (…) { }` は文として扱う。最初の文より後にある using ディレクティブは移動せず、`compile_error` とする。`expression` は using ディレクティブを受け付けない。
- **FR-009**: 評価コードの using が暗黙の using と重なるときは、評価コードの指定を優先する。同名の別名を定義した場合は暗黙の別名を付けない。同じ名前空間を指定した場合は、重複による診断を出さない。
- **FR-010**: using ディレクティブを含むコードでも、診断の行と列は渡されたコードでの位置とする。using ディレクティブ自体の誤りも同様とする。

### 評価結果のコードと終了コード

| `state` | `errors[0].code` | 終了コード | 対象コードの実行 |
| --- | --- | ---: | --- |
| `completed` | なし | 0 | 完了 |
| `running` | なし | 0 | 実行中。`get_eval_status` だけが返し得る |
| `compile_error` | `EVAL_COMPILE_ERROR` | 6 | 未実行 |
| `runtime_error` | `EVAL_RUNTIME_ERROR` | 6 | 途中まで実行 |
| `serialization_error` | `EVAL_SERIALIZATION_ERROR` | 6 | 実行済み |
| `busy` | `EVAL_BUSY` | 6 | 未実行 |
| `unknown` | `EVAL_RESULT_UNKNOWN` | 6 | 不明 |
| `reload_required` | `EVAL_RELOAD_REQUIRED` | 4 | 未実行 |
| `unsupported` | `EVAL_UNSUPPORTED` | 2 | async 構文は未実行、Task の戻り値は実行済み |
| `invalid_request` | `INVALID_ARGUMENT` | 2 | 未実行 |
| `request_conflict` | `EVAL_REQUEST_CONFLICT` | 2 | 今回の要求は未実行 |

表にない `state` は `OPERATION_FAILED`、終了コード 6 とする。終了コードの意味は [tools-system](tools-system.md#各カテゴリに共通する-cli-の応答) に従う。終了コード 6 でもコードが実行済みの場合があるため、変更を伴う評価は実際の状態を確かめてから再実行する。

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
- **AC-003**: コンパイルエラー、例外の送出、`reload_required` となる評価は、`success: false` と表のコードを返し、表の終了コードで終わる。`data` は Bridge が返した評価結果と一致する。
- **AC-004**: 警告の診断だけを含む `completed` の評価は、`success: true`、終了コード 0 となる。
- **AC-005**: 失敗した評価の `requestId` を `get_eval_status` に渡すと、元の評価と同じ `data`、コード、終了コードになる。保存されていない ID は `EVAL_RESULT_UNKNOWN` となる。
- **AC-006**: 成功する評価と失敗する評価を1つの `batch` で実行すると、前者は `ok: true`、後者は `ok: false` となり、`batch` は失敗した評価のコードと終了コードで終わる。
- **AC-007**: テキスト出力では、失敗した評価のコードと原因を標準エラー出力で確認できる。
- **AC-008**: `statements` で `using System.Linq;` に続けて `return new[]{3,1,2}.OrderBy(x => x).First();` を評価すると、`completed`、`value: 1`、診断0件となる。`using static UnityEngine.Mathf;` と `using R = System.Random;` を先頭に置いたコードも、それぞれの名前を使って評価できる。
- **AC-009**: `using Object = System.Object;` に続けて `return typeof(Object).FullName;` を評価すると `System.Object` を返す。`using System;` を先頭に置いても診断は増えない。
- **AC-010**: 1行目に using ディレクティブ、3行目に未定義の名前を含むコードは、3行目の元の列を示す `compile_error` となる。存在しない名前空間の using は、そのディレクティブの行を示す `compile_error` となる。
- **AC-011**: 先頭の `using var` と `using (…) { }` は、対象を破棄する文として動作する。文の後に置いた using ディレクティブと、`expression` に渡した using ディレクティブは `compile_error` となる。

## 非機能要件

- **NF-001**: 同一ドメインでキャッシュ済みの同じコードを再評価したとき、追加のコンパイルは0回とする。using ディレクティブを含むコードも同じとする。旧記録の Editor 前面時の p50 14〜25 ms は観測値として扱う。

## 依存仕様

- [architecture](../core/architecture.md) の CLI と実行先の責務分担に従う。
- [tools-system](tools-system.md) の JSON 応答と終了コードに従う。

## 変更履歴

- v3 r1（2026-12-27、[#694](https://github.com/akiojin/unity-cli/issues/694)）`statements` の先頭にある using ディレクティブを受け付ける FR-007〜010、AC-008〜011 を新設し、NF-001 の対象に加えた。従来はメソッド本体の using 文として解釈され、原因の分からない複数のコンパイルエラーになっていたため。`usings` 引数は設けない。判断元は 2026-12-23 の akiojin による[トリアージ結果](https://github.com/akiojin/unity-cli/issues/694#issuecomment-7988630495)。
- v2 r1（2026-12-23、[#692](https://github.com/akiojin/unity-cli/issues/692)）失敗した評価を終了コード 0 としていた挙動を改め、FR-003〜006、AC-003〜007 とコード表を新設。CLI 共通の終了コードだけを見る呼び出し元が、失敗を成功と扱っていたため。既定で失敗とし、`--fail-on-error` は設けない。判断元は 2026-12-23 の akiojin による[トリアージ結果](https://github.com/akiojin/unity-cli/issues/692#issuecomment-7988628541)。
- v1 r1（2026-12-14、[#673](https://github.com/akiojin/unity-cli/issues/673)）旧 [Tool Catalog / Editor](https://github.com/akiojin/unity-cli/blob/85d7966ac7e320377dbe2bcadbd22925d2224b6b/docs/tools.md#L531-L593) から移行。FR-001〜002、AC-001〜002、NF-001 は転記時に付番。
