# unity-cli の仕様管理

移行済み領域の仕様正本はこのディレクトリに置く。利用者のセットアップ・操作手順は[ルート README](../README.md) に集約する。Issue では議論、変更要求、バグ、作業と検証結果を管理する。

## 分類と索引

| 領域 | 仕様 ID | 範囲 |
| --- | --- | --- |
| core | [constitution](core/constitution.md) | 開発原則、テスト、配布、ライセンス、ガバナンス |
| core | [architecture](core/architecture.md) | CLI、Unity Editor Bridge、C# LSP の責務と通信 |
| player | [runtime-player](player/runtime-player.md) | Development Player 共通の起動、認証、ツール、配布時の除外 |
| player | [ios-device](player/ios-device.md) | iOS 固有の署名、認証情報、USB 転送と状態判定 |

ツール契約は後続スライスでカテゴリ別に `tools/` へ移す。未移行の文書は従来の場所で管理する。[ベンチマーク](../docs/benchmarks/)と[検証記録](../docs/verification/)は証跡として残し、該当仕様から参照する。

## ファイルと不変 ID

- 1仕様につき `specs/<area>/<id>.md` を1つ置く。仕様 ID は英小文字・数字とハイフンで表し、リポジトリ全体で一意にする。版、Issue 番号、ディレクトリのパスは識別子に含めない。改版・移動後も同じ ID を使い、廃止時もファイルを残して `status: retired` とする。
- YAML フロントマターは `id`、`title`、`area`、`version`、`revision`、`status`、`depends_on`、`issues`、`supersedes_issues` を持つ。末尾3項目は依存仕様 ID、関連 Issue 番号、正本を引き継いだ旧仕様 Issue 番号の配列。文書からの移行で引き継ぐ Issue がなければ `supersedes_issues: []` とする。
- 本文の必須節は「目的と対象範囲」「対象外」「用語」「振る舞い」「機能要件」「受け入れ基準」「非機能要件」「依存仕様」「変更履歴」。設計の詳細は必要に応じて「設計」に置く。
- 機能要件は `FR-001`、受け入れ基準は `AC-001`、非機能要件は `NF-001` のように、仕様内で種別ごとに連番を付ける。本文では `- **AC-001**: …` の形で一度だけ定義する。外部からは `runtime-player/AC-001` のように仕様 ID と組で参照する。
- 基準 ID は版をまたいで不変。順序が変わっても振り直さない。追加には次の未使用番号を使い、廃止済みの番号は再利用しない。分割・統合時は旧 ID と引き継ぎ先を変更履歴に残す。移行時は旧文書の節・番号との対応を残し、無番号の項目には「転記時に付番」と記す。
- 受け入れ基準には条件、操作、観測できる結果を書く。達成状況は証跡で追う。**非機能要件は必須**とし、数値と計測条件を明記する。該当しなければ「なし」と明記する。出典にない性能目標を補わない。

## 版と確定記録

1. 初版は `version: 1`、`revision: 1`。意味が変わる変更では version を1増やして revision を1に戻す。誤字、表現、参照だけの修正では revision だけを1増やす。版ごとのファイルは作らない。
2. 仕様変更は実装に先立ち `develop` 向け PR で提案する。変更履歴に日付、版・改訂、変更した基準 ID、差分と根拠を記し、PR 本文に対象仕様と判断元を記載する。オーナー判断は日付・決定者・決定内容・コメントへのリンクを残す。
3. 必須 CI を経た PR のマージで確定する。マージ前の履歴日付は起案・転記日であり、確定日時、実行者、PR 番号、マージコミット SHA は GitHub のマージ記録と Git 履歴で確認する。自動マージの設定だけでは確定しない。
4. 実装・検証の記録には仕様 ID、版・改訂、参照コミット SHA と対象基準 ID を残す。たとえば fetch 後に `git log --first-parent --oneline origin/develop -- specs/player/runtime-player.md` で統合履歴をたどり、`git show <SHA>:specs/player/runtime-player.md` で当時の本文を確認する。

[移行方針 #673](https://github.com/akiojin/unity-cli/issues/673) は 2026-12-14 のオーナー決定。iOS の[移行元訂正](https://github.com/akiojin/unity-cli/issues/673#issuecomment-7690476465)も参照。
