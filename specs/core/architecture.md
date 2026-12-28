---
id: architecture
title: CLI・Unity Editor Bridge・C# LSP の構成と通信
area: core
version: 2
revision: 1
status: current
depends_on: [constitution]
issues: [673, 697]
supersedes_issues: []
---

## 目的と対象範囲

Rust CLI、Unity Editor Bridge、C# LSP の責務と境界を定める。コマンドの振り分け、Editor との認証付き通信、LSP の起動・代替経路、ビルドと配布を扱う。

## 対象外

各ツールの個別スキーマ、[Development Player](../player/runtime-player.md) と [iOS 実機](../player/ios-device.md) の発見・起動条件、詳細なインストール手順。利用者向けの設定と操作例は [README](../../README.md#configuration) に置く。

## 用語

- **Bridge** は Unity Editor 内で TCP を待ち受け、シーン、アセット、コンポーネントなどを操作する C# の UPM パッケージ。
- **unityd** は CLI の代わりに Editor への接続を保持するプロセス。
- **LSP** は C# のシンボル、参照、インデックス、編集を扱う言語サーバー。**lspd** はそのセッションを管理する常駐プロセス。
- **ローカルインデックス**は LSP を使わずに検索するための正規表現ベースの索引。
- **ロックファイル**は Bridge が Editor ごとに書く `~/.unity-cli/editors/<pid>.json`。場所は `UNITY_CLI_EDITORS_DIR` で変更できる。
- **レジストリ**は `instances list --ports` と `instances set-active` で追加した接続先の一覧。

## 振る舞い

CLI が要求を解析して実行先を決める。ローカルで完結する操作は Editor に接続しない。Editor 操作では CLI または unityd が対象 Editor の認証情報を読み、TCP でコマンドを送り、JSON の結果を受け取る。C# の解析・編集では CLI が LSP を直接、または lspd 経由で利用する。

```text
unity-cli (Rust)
  ├─ ローカル処理、ローカルインデックス
  ├─ 直接または unityd 経由 ─ TCP / JSON ─ Unity Editor + UPM Bridge
  └─ 直接または lspd 経由 ── 標準入出力 ─ C# LSP (.NET 10)
```

## 機能要件

- **FR-001**: Rust CLI がコマンドと設定を解釈し、対象インスタンスを解決して、ローカル処理、Editor 操作、LSP 処理を振り分ける。`read`、`search`、`list_packages` などはローカルで処理する。
- **FR-002**: Bridge は TCP 接続でコマンドを受け、認証後に Editor 操作を実行し、JSON で結果を返す。各フレームは4バイトのビッグエンディアン長ヘッダと、そのバイト数の UTF-8 JSON からなる。
- **FR-003**: CLI と unityd は接続先の `~/.unity-cli/editors/<pid>.json` から `authToken` を取得し、各要求に付ける。Bridge はメインスレッドのキューやバックグラウンド処理へ渡す前に検証する。ドメインリロードでトークンを更新し、再接続時に読み直す。
- **FR-004**: 未設定時と設定読込失敗時は loopback で待ち受ける。明示的に非 loopback へバインドする場合は起動時に Editor Console へ警告する。平文 TCP であり、同じ OS ユーザーのファイルを読めるプロセスからの隔離は保証しない。
- **FR-005**: 既定ではトークンの欠落・不一致を `UNAUTHORIZED` で拒否する。移行期間中だけ、Editor 起動時の `UNITY_CLI_ALLOW_UNAUTHENTICATED=1` で欠落を許す。CLI で同じ設定を検出したら標準エラーに非推奨警告を出す。不一致は常に拒否する。
- **FR-006**: C# LSP を子プロセスとして起動・管理し、標準入出力で LSP メッセージを交換する。シンボル検索、参照解析、インデックス構築・更新を行う。
- **FR-007**: `get_symbols`、`find_symbol`、`find_refs`、`build_index` は下表のモードに従う。代替時は `backend`、`fallbackReason`、`fallbackDetail` を応答に含める。
- **FR-008**: `write_csharp_file` など LSP による書き込みではモード未設定時に直接セッションを使う。`auto` または `required` を明示した場合に lspd を使う。検索向けのインデックス代替で書き込み成功を返さない。
- **FR-009**: Rust CLI はソースビルドと crates.io、Bridge は Git URL による UPM 導入に対応する。C# LSP は `lsp/Server.csproj` からビルドでき、導入後の起動は CLI が管理する。
- **FR-010**: `instances prune` は、終了した Editor の残存ファイルと、応答しないレジストリ項目を削除する。削除条件は[次節の表](#instances-prune-の削除条件)に従う。明示的に実行したときだけ削除し、発見処理や `instances list` からは自動実行しない。
- **FR-011**: グローバルの `--dry-run` を指定した `instances prune` は、同じ条件で判定した対象を返し、ファイルもレジストリも変更しない。レジストリ項目の接続確認は行う。
- **FR-012**: `instances prune` は対象ごとに種類、識別子、理由、結果（削除、対象、スキップ、失敗）を返す。レジストリ項目の理由には、1回の接続確認に失敗しただけであり、停止中やリモートの Editor の場合もあることを示す。`--output json` に対応する。
- **FR-013**: 1件の削除に失敗しても残りの処理を続ける。失敗が1件以上あれば `success: false`、`OPERATION_FAILED`、終了コード 6 とし、全件の結果を `data` に残す。解析できないファイルはスキップとして報告し、それだけでは失敗としない。

### instances prune の削除条件

期限は既定で24時間とし、`--older-than-hours <N>`（1以上の整数）で変更できる。

| 対象 | 削除する条件 |
| --- | --- |
| ロックファイル `<pid>.json` | 記録された pid のプロセスが存在せず、**かつ** heartbeat が期限より古い。削除の直前に読み直し、条件を満たさなくなっていれば残す |
| 一時ファイル `<pid>.json.<guid>.tmp`、`<pid>.json~RF<hex>.TMP` | ファイル名がどちらかの形式と完全に一致し、最終更新が期限より古い。対応するロックファイルの有無は条件にしない |
| レジストリ項目 | 接続確認の結果が `down` で、`instances set-active` で選択中ではない |

`<pid>` は10進数、`<guid>` は32桁の16進数、`<hex>` は1桁以上の16進数とする。表にないファイル、ディレクトリ、シンボリックリンクは削除しない。

## 受け入れ基準

- **AC-001**: Editor を起動していないプロジェクトでもローカル読取が成功する。複数 Editor がある場合には、対象を指定したシーン操作の結果が選択した Editor から返る。
- **AC-002**: マルチバイト文字を含む要求・応答で、ヘッダが JSON の UTF-8 バイト数と一致し、受信側がフレームごとに復元できる。
- **AC-003**: 既定設定の `ping` と `eval_csharp` で欠落・誤トークンを渡すと、実行前に拒否される。ドメインリロード後、旧トークンは拒否され、再接続で取得した新トークンは認証に成功する。
- **AC-004**: 設定読込に失敗しても外部アドレスで待ち受けない。非 loopback を明示した場合には起動時の警告を確認できる。
- **AC-005**: 移行期間中、Editor の設定値が厳密に `1` のときだけ旧クライアントのトークン欠落を許容し、誤トークンは拒否する。CLI に同じ値を指定すると標準エラーに警告が出る。
- **AC-006**: LSP が利用可能なプロジェクトでインデックスを構築し、C# の既知のシンボルと参照を検索できる。lspd が起動途中で終了した場合は期限を待ち切らず失敗し、待ち時間と `lspd.log` の場所を示す。
- **AC-007**: LSP 未導入、起動失敗、応答期限超過を個別に再現し、`auto` では索引結果と理由、`required` ではエラーを確認する。`off` では LSP を使わず `fallbackReason: "lsp_disabled"` を返す。
- **AC-008**: 同じ C# 書き込み要求で、モード未設定時には直接セッション、`auto`・`required` 明示時には lspd を経由することを確認できる。
- **AC-009**: ソースから CLI と LSP をビルドできる。公開 CLI の導入と Git URL からの Bridge 導入後、対象 Editor の認証済み ping と LSP の存在確認が成功する。
- **AC-010**: pid が存在せず heartbeat が期限より古いロックファイルは `instances prune` で削除される。pid が存在する場合と、heartbeat が期限内の場合は、それぞれ残る。
- **AC-011**: 期限より古い2形式の一時ファイルは削除される。期限内の一時ファイル、形式が一致しないファイル、解析できないロックファイルは残り、解析できないものはスキップとして報告される。
- **AC-012**: 応答しないレジストリ項目は削除される。応答する項目と選択中の項目は、選択中の Editor が停止していても残る。
- **AC-013**: 同じ状態で `--dry-run` を付けた結果は、付けない場合の削除対象と一致し、ファイルとレジストリの内容は変わらない。
- **AC-014**: 削除できないファイルを1件含む状態で実行すると、残りの対象は削除され、失敗した対象と理由が `data` に残り、終了コード 6 となる。対象が0件の場合と、ディレクトリが存在しない場合は終了コード 0 となる。
- **AC-015**: 終了した Editor のロックファイルがある状態で `instances list` と接続先の解決を行っても、ファイルは削除されない。

## 非機能要件

- **NF-001**: Editor ごとに256ビットのランダムトークンを生成する。POSIX では秘密の書き込み前にロックファイルをモード `0600` にし、heartbeat 更新時も同じ権限でアトミックに置換する。`instances list` と診断出力で平文トークンの出現は0件とする。`instances prune` の出力も同じとする。
- **NF-002**: 応答しない LSP に対し、`auto` の検索が LSP を待つ上限は既定で10,000ミリ秒。`UNITY_CLI_LSP_AUTO_TIMEOUT_MS` で上書きできる。計測対象は代替判断までの LSP 待ち時間に限る。
- **NF-003**: 自動起動した lspd が生存中に ping 応答を待つ上限は既定で60,000ミリ秒。`UNITY_CLI_LSPD_START_TIMEOUT_MS` で上書きできる。早期終了時は AC-006 に従う。

## 設計

### コンポーネントと実装箇所

Rust CLI は Edition 2021、引数解析は clap、非同期処理は tokio、JSON は serde_json を使う。Bridge の名前空間は `UnityCliBridge`。言語サーバーは C# と .NET 10 を使う。

| 責務 | 実装 |
| --- | --- |
| 起動とサブコマンド | `src/main.rs`、`src/cli.rs` |
| 設定とインスタンス管理 | `src/core/config.rs`、`src/core/instances.rs` |
| TCP とツール振り分け | `src/unity/transport.rs`、`src/app/runner.rs` |
| ツール定義とローカル実行 | `src/tooling/tool_catalog.rs`、`src/tooling/local_tools.rs` |
| Unity Editor 連携 | `UnityCliBridge/Packages/unity-cli-bridge/` |
| 言語サーバー管理と本体 | `src/lsp/`、`lsp/` |

### LSP モードと設定

| `UNITY_CLI_LSP_MODE` | FR-007 の検索・索引処理 |
| --- | --- |
| 未設定または `auto` | LSP を優先する。未導入なら `unity-cli lsp install` をバックグラウンドで起動する。未導入・起動失敗・期限超過では `backend: "index"` に切り替える |
| `off` | 常にローカルインデックスを使う |
| `required` | LSP の失敗を呼び出し元へ返す |

Editor 接続の既定は `127.0.0.1:6400`。`UNITY_CLI_HOST` と `UNITY_CLI_PORT` が接続先、`UNITY_PROJECT_ROOT` がプロジェクトルート、`UNITY_CLI_TIMEOUT_MS` がコマンド期限を指定する。検索の待ち時間とデーモン起動期限は別々に扱う。

### 移行元との対応

[旧アーキテクチャ概要](https://github.com/akiojin/unity-cli/blob/3c1d13e1407bda5662ecdd7926e994c3d7f2bfa5/docs/architecture.md) に基準 ID がないため転記時に付番した。

| 旧節 | 本仕様の基準 |
| --- | --- |
| 全体構成、コンポーネント詳細 1. Rust CLI | FR-001、AC-001 |
| コンポーネント詳細 2. Unity Editor Bridge、通信プロトコル CLI → Unity Editor | FR-002〜005、AC-002〜005、NF-001 |
| コンポーネント詳細 3. C# LSP、通信プロトコル CLI → LSP | FR-006〜008、AC-006〜008、NF-002〜003 |
| 環境変数 | FR-001、FR-004〜008、NF-002〜003、[利用者向け設定](../../README.md#configuration) |
| ビルドと配布 | FR-009、AC-009 |

旧文書の登録ツール数129件は当時の記載で、固定の受け入れ条件にはしない。旧表の `UNITY_CLI_LSP_COMMAND` と `UNITY_CLI_LSP_BIN` は[実行経路の変更](https://github.com/akiojin/unity-cli/commit/56b6f531f2e8d8cbd1b2bb9b1343513cd0fec762)で読み取りが削除された。旧 MCP 系変数の扱いは [constitution](constitution.md) の FR-002 に従う。認証移行措置の廃止予定は旧文書の「次のマイナーリリース」を引き継ぎ、本移行で新しい期限を設定しない。

## 依存仕様

[constitution](constitution.md) の CLI 中心設計、Rust 優先、LSP 統合、配布原則に従う。

## 変更履歴

- v2 r1（2026-12-27、[#697](https://github.com/akiojin/unity-cli/issues/697)）`instances prune` の FR-010〜013、AC-010〜015 と削除条件を新設し、NF-001 の対象に加えた。異常終了した Editor のロックファイルと一時ファイル、使わなくなった接続先が残り続けるため。コンテナーからはホストの pid が見えないので、pid と heartbeat の両方を条件とし、自動削除は行わない。判断元は 2026-12-23 の akiojin による[トリアージ結果](https://github.com/akiojin/unity-cli/issues/697#issuecomment-7988633196)。
- v1 r1（2026-12-14、[#673](https://github.com/akiojin/unity-cli/issues/673)）旧文書を FR-001〜009、AC-001〜009、NF-001〜003 に整理。設定・導入手順をルート README に集約し、旧設定と移行措置の出典を記録。
