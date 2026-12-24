# unity-cli の仕様管理

移行済み領域の仕様正本はこのディレクトリに置く。利用者のセットアップ・操作手順は[ルート README](../README.md) に集約する。Issue では議論、変更要求、バグ、作業と検証結果を管理する。

## 分類と索引

| 領域 | 仕様 ID | 範囲 |
| --- | --- | --- |
| core | [constitution](core/constitution.md) | 開発原則、テスト、配布、ライセンス、ガバナンス |
| core | [architecture](core/architecture.md) | CLI、Unity Editor Bridge、C# LSP の責務と通信 |
| player | [runtime-player](player/runtime-player.md) | Development Player 共通の起動、認証、ツール、配布時の除外 |
| player | [frame-clocks](player/frame-clocks.md) | 描画フレーム、物理 tick、ゲーム独自 tick と入力時刻 |
| player | [frame-trace](player/frame-trace.md) | 端末内の記録、統計、入力遅延と観測負荷 |
| player | [frame-agent](player/frame-agent.md) | Player 内の観測・判断・入力と条件別の反復試行 |
| player | [frame-replay](player/frame-replay.md) | 入力の記録、等速リプレイ、差異検出と Step mode |
| player | [frame-input](player/frame-input.md) | 標準入力の注入、フレーム予約、取消と互換応答 |
| player | [android-device](player/android-device.md) | Android 開発ビルド、adb 転送と状態判定 |
| player | [ios-device](player/ios-device.md) | iOS 固有の署名、認証情報、USB 転送と状態判定 |

## Tool Catalog

Registered tool total: 156 — Runtime Tool APIs (145 tools) + Reference Cache (11 tools)

`tool list` のカテゴリ名と仕様 ID の対応を示す。実行時に検出するプロジェクト固有のツールは件数に含めない。共通の [JSON 応答と終了コード](tools/tools-system.md#各カテゴリに共通する-cli-の応答)は System に置く。操作方法と実行例は [README](../README.md#tool-guide) を参照。

| 仕様 ID | カテゴリ | 件数 | 範囲 |
| --- | --- | ---: | --- |
| [tools-scenes](tools/tools-scenes.md) | Scenes | 7 | シーンの保存・読み込みとベイク |
| [tools-gameobjects](tools/tools-gameobjects.md) | GameObjects | 6 | シーン内のオブジェクトの作成、検索、変更、削除 |
| [tools-components](tools/tools-components.md) | Components | 9 | コンポーネントの追加、参照、編集、削除 |
| [tools-animator](tools/tools-animator.md) | Animator | 6 | アニメーションの作成、数値カーブの編集、再生状態の取得 |
| [tools-timeline](tools/tools-timeline.md) | Timeline | 2 | トラック、クリップ、ディレクターの検査と編集 |
| [tools-prefabs](tools/tools-prefabs.md) | Prefabs | 9 | Prefab の作成、継承、差分操作と接続解除 |
| [tools-assets](tools/tools-assets.md) | Assets | 9 | アセットの分析、作成、インポート設定とオーディオ編集 |
| [tools-visual-effect-graph](tools/tools-visual-effect-graph.md) | Visual Effect Graph | 6 | グラフの検査、編集、実行と SDF 生成 |
| [tools-addressables](tools/tools-addressables.md) | Addressables | 3 | グループとエントリの管理、解析、コンテンツビルド |
| [tools-code-lsp](tools/tools-code-lsp.md) | Code / LSP | 21 | C# の検索、編集、コンパイル状態確認とホットリロード |
| [tools-input-system](tools/tools-input-system.md) | Input System | 17 | アクション定義、仮想デバイス入力と状態取得 |
| [tools-ui](tools/tools-ui.md) | UI | 5 | UI 要素の検索、状態取得、クリックと値の設定 |
| [tools-playback-testing](tools/tools-playback-testing.md) | Playback & Testing | 6 | Play Mode の制御とテストの実行・結果取得 |
| [tools-player-builds](tools/tools-player-builds.md) | Player Builds | 3 | スタンドアロンと署名済み iOS Player のビルド、照会、取消 |
| [tools-profiler](tools/tools-profiler.md) | Profiler | 4 | プロファイラーの記録、状態取得とメトリクス取得 |
| [tools-editor](tools/tools-editor.md) | Editor | 23 | エディター操作、設定、パッケージ、コンソールと C# 評価 |
| [tools-screenshots-video](tools/tools-screenshots-video.md) | Screenshots & Video | 5 | 画面取得、画像解析と動画記録 |
| [tools-system](tools/tools-system.md) | System | 4 | 接続診断、コマンド統計、パッケージと拡張ツールの列挙 |
| [tools-reference-cache](tools/tools-reference-cache.md) | Reference Cache | 11 | UnityCsReference のローカル取得、検索、比較、整理 |

[ベンチマーク](../docs/benchmarks/)と[検証記録](../docs/verification/)は証跡として残し、該当仕様から参照する。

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
