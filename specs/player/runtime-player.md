---
id: runtime-player
title: Development Player の接続とランタイム操作
area: player
version: 2
revision: 2
status: current
depends_on: [architecture]
issues: [155, 440, 441, 446, 577, 581, 673, 679, 680, 688]
supersedes_issues: []
---

## 目的と対象範囲

ビルド済みの Development Player に CLI から接続し、ゲームの状態を調べ、ゲーム側が明示的に公開したツールを実行する。Standalone の発見と Player 共通の実行契約を扱う。iOS の接続経路と認証情報の受け渡しは [ios-device](ios-device.md) が定める。

## 対象外

Release Player の遠隔操作、Editor のアセット編集・ベイク・任意コード実行、公式 Runtime Pipeline の登録機構や通信形式の再実装。組み込みツールには Transform の書き換え、時間制御を含めない。

## 用語

- **本体**はリスナー、起動処理、認証、発見、レジストリを含む `UnityCliBridge.RuntimeBridge` アセンブリ。属性などを提供する共有部 `UnityCliBridge.Runtime` と区別する。
- **スタンプ**はビルド時に Resources に置く `UnityCliBridge/RuntimeStamp`。Bridge の版と元のプロジェクトを Player に伝える。
- **ロックファイル**は実行中の Player が公開する端点と認証情報の記録。ビルドごとに作るスタンプとは寿命が異なる。

## 振る舞い

ビルド時に本体の同梱条件を判定し、結果をログに出す。起動した Player が TCP で待ち受ける。CLI は明示された対象を選び、認証した `ping` で種別と版を確かめ、その Player が返す `list_tools` の範囲で操作する。Editor と Player が同時に動く環境でも対象を暗黙に切り替えない。

## 機能要件

- **FR-001**: Player には `UNITY_CLI_RUNTIME` が定義された Development Build に限って本体とスタンプを含める。コンパイル時に除外し、起動時にも `Debug.isDebugBuild` を確認する。共有属性だけではリスナーを起動できない。
- **FR-002**: Player は UnityEditor に依存せず、シーンをまたいで単一のホストを維持する。既定の loopback で待ち受け、外部への明示的なバインドには警告を出す。終了時に待ち受けを閉じ、自分のロックファイルを片付ける。
- **FR-003**: Standalone は起動ごとに暗号学的乱数で認証トークンを生成し、ロックファイル経由で渡す。要求ごとに定数時間比較で検証する。既定では欠落と不一致を拒否する。`UNITY_CLI_ALLOW_UNAUTHENTICATED=1` で欠落を許す場合も、誤った資格情報を受理しない。認証失敗後に別の Player へ再送しない。
- **FR-004**: 既定の対象は Editor。`--target player` または `UNITY_CLI_TARGET=player` のときに Player を発見する。実ポートを優先し、プロジェクト指定や作業ディレクトリで候補を絞る。明示した host・port による直接指定も維持する。
- **FR-005**: Player 対象の一覧と入力スキーマは接続相手のカタログに従う。組み込みは `ping`、`list_tools`、`get_logs`、`clear_logs`、`get_hierarchy`、`find_gameobject`、`get_gameobject_details`、`get_component_values`、`take_screenshot`、`quit_player`、[frame-trace](frame-trace.md) の記録・取得と [frame-input](frame-input.md) の入力注入・予約操作。描画対象は Player のフレームに限る。
- **FR-006**: `[UnityCliTool]` の既定対象は Editor。Player を対象に含む公開 static・同期・非ジェネリックなメソッドを反射で探索し、名前、引数、重複、予約名を検査する。カスタムツールが見つからない場合はストリッピングと `link.xml` を案内する。Unity API を扱う処理はメインスレッドのキューで実行する。
- **FR-007**: 4バイトのビッグエンディアン長と UTF-8 JSON を使い、要求の `id`、`type`、`authToken`、`params` を既存の通信契約に合わせる。CLI は `success`、`command`、`data`、`errors`、`warnings` を返す。変更結果が不明な要求を自動再送しない。

## 受け入れ基準

- **AC-001**: 定義ありの Development Player を起動しシーンを切り替えても、認証した `ping` が同じホストで成功し、`endpointKind` が `player` となる。待ち受けは重複しない。
- **AC-002**: 既定の認証設定で正しいトークンを渡した要求だけが成功し、欠落・誤入力では `UNAUTHORIZED` を返す。トークンの異なる別プロセスに資格情報を流用しない。
- **AC-003**: Editor と Player が共存しても対象省略時は Editor を選ぶ。Player 指定時、生存候補が1件ならその実ポートへ接続し、0件なら `PLAYER_NOT_FOUND`、複数なら `AMBIGUOUS_PLAYER` と候補を返す。古い記録や終了済み PID を選ばない。
- **AC-004**: 実 Player で一覧取得とサンプルツール呼び出しが成功する。Editor 専用ツールや `eval_csharp` は一覧に現れず、直接要求しても実行できない。変更系の dry-run でゲーム状態は変化しない。
- **AC-005**: 同じ操作の text と JSON で終了コードが一致する。成功は0、一般エラーは1、入力不正は2、認証拒否は3、前提不足は4、複数候補・操作失敗は6、Player 不在は7。JSON では失敗理由を `errors`、候補を `data.candidates` で識別できる。8はテスト失敗用に残す。
- **AC-006**: 下記の除外検査で、定義ありの非 Development と定義なしの Development の両方に本体とスタンプがなく、待ち受けとロックファイルも生じない。同条件の陽性対照では本体、スタンプ、認証済み応答を確認できる。
- **AC-007**: 公式 Runtime Pipeline と併用しても、公式の設定・登録コマンド・発見ファイルを変更せず、独立したポートで動作する。共通のゲーム状態を変える試験は直列に行い、接続元を記録する。
- **AC-008**: 旧設計の成果物として、認証と除外、CLI の選択とエラー、ツールと実機 E2E の3分割案を、各検証条件とともに追跡できる。これは移行時の履歴保全の基準であり、実装 Issue の再作成は不要。

## 非機能要件

- **NF-001**: Standalone 起動時の乱数は32バイト。Unix のロックファイルは初回と更新後の双方でモード `0600`。一覧、候補 JSON、エラー、ログで平文トークンの出現件数を測り、0件とする。
- **NF-002**: 既定の開始ポートは6400、競合時は追加20ポートまでを試す。ロックファイルは5秒間隔で更新し、発見時に最終更新から120秒を超えた候補を除く。ゲーム内の時間倍率に依存させない。
- **NF-003**: キューの処理予算は既定で1フレーム8ミリ秒。実時間で予算を使い切ったら残りの要求を次フレームへ送る。個々の処理の完了時間に対する上限とは区別する。

## 設計

### 発見と配布境界

`~/.unity-cli/players/<pid>.json` を Editor と別に管理し、`UNITY_CLI_PLAYERS_DIR` で変更できる。`kind: player`、PID、プロジェクトパス、製品名、アプリと Bridge の版、host、設定ポート、実ポート、heartbeat と資格情報を保持する。同じ OS ユーザーから秘密を隠せるとは想定しない。

本体 asmdef は対象の `UNITY_CLI_RUNTIME` を要求する。Editor 内でのテスト用コンパイルには `UNITY_EDITOR`、Player には Unity 6 の `DEVELOPMENT_BUILD` または Unity 7 のビルド単位の `UNITY_CLI_DEVELOPMENT_PLAYER` を使う。Unity 7 の `build_player` は対象の明示設定と `BuildOptions.Development` が両方ある場合だけ、アセンブリ選択前に `BuildPlayerOptions.extraScriptingDefines` に後者を追加する。Player Settings には保存しない。入力処理、スタンプ生成、リンカーと配布前の検査でも同じ配布条件を守る。

### 除外検査

同じコミット、シーン、Unity 版、バックエンドから、出力先を分けて Development と明示設定の有無を組み合わせた4条件をクリーンビルドする。明示設定ありの Development の直後に設定を残して Release を作り、本体とスタンプの混入がないことを確認する。Windows の再現例は次のとおり。

```sh
python scripts/e2e-runtime-strip.py --editor "C:/Program Files/Unity/Hub/Editor/6000.3.30f1" --work E:/tmp/strip --run --cli target/release/unity-cli.exe
```

Mono は managed DLL と型情報、IL2CPP は入力アセンブリ、生成 C++、native binary と `global-metadata.dat` を調べ、ビルドレポートとともに保存する。成果物のファイル名、ASCII と UTF-16 のマーカー、Resources のスタンプを検査する。共有部と本体を区別し、文字列が残った場合は内容を記録する。検索失敗、証跡欠落、陽性対照不成立は合格にしない。`nm` や文字列検索だけで除外を断定しない。

実行時は発見先を隔離し、macOS では `lsof -nP -a -p <PLAYER_PID> -iTCP -sTCP:LISTEN` で待ち受けも照合する。[Windows の検証証跡](../../docs/verification/issue-581-windows/README.md)と[旧 macOS 検査コマンド](https://github.com/akiojin/unity-cli/blob/e83c7ff2d5c1ea0239b1e44f7388698c89c22427/docs/design/runtime-player.md#L162-L220)を参照。旧コマンドの型名と起動変数は当時の案に対応する。

### 旧基準の対応

[旧設計原文](https://github.com/akiojin/unity-cli/blob/e83c7ff2d5c1ea0239b1e44f7388698c89c22427/docs/design/runtime-player.md)の AC-1 は5項目に分かれる。以下の移行先はすべて `runtime-player` 内の不変 ID。

| 旧文書 | 移行先 | 引き継ぎ内容と後続決定 |
| --- | --- | --- |
| §1 AC-1a | AC-001 | 起動とコンパイル境界。旧起動変数の案を手動定義と Development 条件に更新 |
| §2 AC-1b | AC-002 | 要求認証。認証省略に関する旧案は #577 §4.3 に従い更新 |
| §3 AC-1c | AC-003 | 旧 `--runtime`・`--runtime-path`、sessionId 付き port-file 案を `--target player` と PID 別ロックファイルに更新 |
| §4 AC-1d | AC-004 | 初期候補を #577 の組み込み集合と対象指定ツールに更新 |
| §5 AC-1e | AC-005 | エラーと終了コード。旧 `RUNTIME_*` は提案名 |
| §6 AC-2 | AC-006 | 陽性対照と Release 除外。#581 に従い定義なしも検査 |
| §7 AC-3 | AC-007 | 公式との共存と安全境界。公式 wire 互換は保証しない |
| §8 AC-4 | AC-008 | 後続案 A は認証・除外、B は候補・終了コード、C は操作・切断時の後始末。Apple Silicon、Unity 2022.3.62f3 と 6000.3.25f1、Mono と IL2CPP が旧案の検証条件 |

[原 Issue #446](https://github.com/akiojin/unity-cli/issues/446) の AC-5 は親 Issue への報告作業で、旧文書の製品基準には含まれない。

## 依存仕様

[architecture](../core/architecture.md) の通信フレームを共有する。Player の起動条件と認証情報の受け渡しは本仕様に従う。[設定](../../README.md#configuration)も参照。

## 変更履歴

- v2 r2（2026-12-15）[#688](https://github.com/akiojin/unity-cli/issues/688) により Unity 7 のビルド単位の条件と4条件の除外検査を明記。FR-001 の配布条件は維持。
- v2 r1（2026-12-14）[#680](https://github.com/akiojin/unity-cli/issues/680) と [#679](https://github.com/akiojin/unity-cli/issues/679) により FR-005 に記録と入力を追加。入力注入を対象に含める。

- v1 r2（2026-12-14、[#673](https://github.com/akiojin/unity-cli/issues/673)）FR-007 が共有する通信仕様の参照先を移行。基準の意味と ID に変更なし。
- v1 r1（2026-12-14、[#673](https://github.com/akiojin/unity-cli/issues/673)）旧設計8項目を AC-001〜008 に対応付け、FR-001〜007 と NF-001〜003 を整理。[#577 の設計](https://github.com/akiojin/unity-cli/issues/577#issuecomment-7318378230)、[12月3日のオーナー決定](https://github.com/akiojin/unity-cli/issues/577#issuecomment-7356882003)、[12月6日の #581 除外決定](https://github.com/akiojin/unity-cli/issues/581)を反映。
