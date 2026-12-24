---
id: tools-system
title: "System"
area: tools
version: 2
revision: 1
status: current
depends_on: [architecture]
issues: [673, 692]
supersedes_issues: []
---

## 目的と対象範囲

接続診断、コマンド統計、パッケージと拡張ツールの列挙を扱う。

## 対象外

拡張ツールのプロジェクト固有の処理。

## 用語

カスタムツールは Editor から実行時に発見するプロジェクト固有のツール。

## 振る舞い

| Tool                | Description                                                                         |
| ------------------- | ----------------------------------------------------------------------------------- |
| `get_command_stats` | Get bridge command statistics and, via the CLI, merged local transport timing stats |
| `ping`              | Check Unity Editor connectivity                                                     |
| `list_packages`     | List installed packages                                                             |
| `list_tools`        | Discover custom tools and argument schemas in the connected Editor                  |

## 機能要件

- **FR-001**: 「振る舞い」表の各ツールを `System` カテゴリで公開し、記載した操作を提供する。
- **FR-002**: `list_tools` はカスタムツールと引数スキーマを返す。`list_packages` はローカルで実行する。

### 各カテゴリに共通する CLI の応答

`--output json` writes one result envelope to stdout for both success and failure.
Diagnostics go to stderr. Tool-specific fields in this catalog are relative to
`data`; successful arrays (including `tool list` and `batch`) are also inside
`data`. `--help` and `--version` retain their normal informational output.

| Exit | Meaning | Automation action |
| --- | --- | --- |
| 0 | Success | Read `data` |
| 1 | General failure | Inspect `errors` and diagnostics |
| 2 | Invalid arguments (`INVALID_ARGUMENT`) | Correct the command or JSON; do not retry unchanged |
| 3 | Authentication failure (`UNAUTHORIZED`) | Correct credentials before retrying |
| 4 | Unmet precondition | Correct Editor/project settings or required capabilities |
| 6 | Operation failed, potentially retryable | Inspect the preserved Bridge code; retry only when the operation is safe |
| 7 | Editor unreachable (`EDITOR_UNREACHABLE`, `EDITOR_NOT_FOUND`) | Diagnose the target with `doctor`, then reconnect |
| 8 | Completed test run failed (`TEST_FAILED`) | Inspect `data.failures` and fix the tests/product |
| 130 | SIGINT | Interrupted |
| 143 | SIGTERM | Terminated |

Bridge failure codes are preserved verbatim in `errors[].code` and the original
failure payload is retained in `data` (including `details`). Errors without a
Bridge code use `OPERATION_FAILED`, except C# evaluation results, whose code and
exit are derived from `data.state` as listed in
[tools-editor](tools-editor.md#評価結果のコードと終了コード). Response timeouts use `TIMEOUT` (exit 6);
connection failures use `EDITOR_UNREACHABLE` (exit 7). A timeout does not prove
that an operation was not executed: poll its job/request ID before resubmitting.
`AMBIGUOUS_EDITOR` retains exit 6 and lists candidates in `data.candidates`.

`run_tests` starts an asynchronous job and normally exits 0. Poll
`get_test_status` until `data.status == "completed"`: the final poll exits 8 if
tests failed, or 0 if all tests passed. Starting a run is not evidence of a pass.
The signal codes are the standard shell statuses for signal termination;
abruptly terminated processes may not emit a result envelope.

### プロジェクト固有ツールの登録と呼び出し

No CLI rebuild or release is needed. The Editor rebuilds the registry after
each domain load, and discovery reads that registry afresh. Renaming/removing
an attribute takes effect after recompilation. Discovery does not execute user
methods. The Bridge's `list_tools` returns `{tools: [...]}` for custom tools;
the CLI merges these with its builtin catalog.

The public API namespace is **`UnityCliBridge.Tools`**. Methods must be public,
static, synchronous and non-generic. Names match `[a-z][a-z0-9_]*`. Supported
parameter types are `string`, `bool`, `int`, `long`, `float`, `double`, and enums
(case-sensitive named strings). A C# default makes a parameter optional;
otherwise it is required. Only an optional `string` with a `null` default
accepts JSON `null`. `[UnityCliArg]` adds an optional description; names, types
and requiredness come from the method signature. Arrays, arbitrary objects,
`ref`/`out`/`params`, async methods and coroutine methods are not supported.
Return a JSON-serializable value or `void`; avoid returning Unity objects.

Both the CLI and Bridge reject missing, unknown or incorrectly typed arguments
and out-of-range numbers with `INVALID_ARGUMENT` before invoking the method.
Methods run on the existing Unity main-thread queue. Exceptions and result
serialization failures return `CUSTOM_TOOL_FAILED` (CLI exit 6) without
terminating the Editor. A lost response is not automatically retried because
the method may already have changed the project.

`Mutating` defaults to `true`, so `--dry-run` discovers/validates the method but
does not invoke it. Set `[UnityCliTool("read_stats", Mutating = false)]` only
when the method has no side effects. Custom methods are responsible for their
own Undo, persistence and Play Mode behavior, just like other Editor scripts.
Batch commands validate every custom argument object before executing any item.

Builtin names (including CLI-local tools such as `read`) cannot be overridden.
Duplicate custom names reject all conflicting methods. The Editor Console
reports rejected names/signatures with a `CustomTools` warning. For maintainers,
the Bridge reservation list is generated from `TOOL_NAMES` by
`python3 scripts/generate-builtin-tool-names.py`; a Rust test prevents drift.

## 受け入れ基準

- **AC-001**: Editor 向け組み込みツールを `unity-cli tool list --category system` で絞り込むと、「振る舞い」表の4件が重複なく一致する。
- **AC-002**: カスタムツールを登録した Editor に接続して `list_tools` を呼ぶと、その名前と引数スキーマが結果に含まれる。

## 非機能要件

- **NF-001**: プロジェクト内で `list_packages` を実行するとき、Unity Editor への TCP 接続は0回とする。拡張ツールの列挙だけではユーザーメソッドの呼び出しは0回とする。

## 依存仕様

- [architecture](../core/architecture.md) の CLI と実行先の責務分担に従う。

## 変更履歴

- v2 r1（2026-12-23、[#692](https://github.com/akiojin/unity-cli/issues/692)）共通の応答に、C# 評価結果のコードと終了コードを `data.state` から決める規定を追加。終了コードの番号と意味は変更なし。
- v1 r1（2026-12-14、[#673](https://github.com/akiojin/unity-cli/issues/673)）旧 [Tool Catalog / System](https://github.com/akiojin/unity-cli/blob/85d7966ac7e320377dbe2bcadbd22925d2224b6b/docs/tools.md#L655-L662) から移行。FR-001〜002、AC-001〜002、NF-001 は転記時に付番。
