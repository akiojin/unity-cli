---
id: android-device
title: Android Development Player の USB 接続
area: player
version: 1
revision: 1
status: current
depends_on: [runtime-player, tools-player-builds]
issues: [595]
supersedes_issues: []
---

## 目的と対象範囲

Android の Development Player に USB 接続し、既存の Player ツールを実行する。

## 対象外

無線デバッグ、製品 CLI によるインストールや起動、Release への認証情報埋め込み。

## 用語

serial は adb が列挙した端末識別子、devicePort は端末上の待ち受けポート、port はホストの転送ポートを指す。

## 振る舞い

`--target device` は USB 端末を列挙する。複数台なら `--device` または `UNITY_CLI_DEVICE` で指定する。Editor や別の端末へ接続し直さない。

## 機能要件

- **FR-001**: adb は UNITY_CLI_ADB_PATH、ANDROID_HOME、ANDROID_SDK_ROOT、PATH の順で探す。doctor は利用可否とパスを示す。
- **FR-002**: Android のビルド成功後、パッケージとプロジェクトパスを組にして記録する。対象端末へのインストールを照合し、プロジェクト明示、作業ディレクトリの最深一致の順に絞る。複数候補なら停止する。
- **FR-003**: 接続ごとに既存の転送を照合し、消失時に再作成する。記録済みポート、設定ポート、6400〜6420 の順で認証付き ping を行う。forget は対象の転送と記録だけを削除する。

## 受け入れ基準

- **AC-001**: UNITY_CLI_RUNTIME を定義した Development APK をインストールして起動すると、USB 経由で ping が player の pong を返し get_hierarchy がシーンを返す。
- **AC-002**: 未接続、未承認、offline は unreachable とし、接続、RSA 承認、再接続をそれぞれ案内する。インストール済みでプロセスがなければ not-running として起動を案内し、プロセスがあり応答しなければ unresponsive とする。
- **AC-003**: 転送を削除して再接続すると自動復旧する。別端末の転送がある場合も上書きしない。

## 非機能要件

- **NF-001**: 対象の開発ビルドごとに32バイトの乱数を生成する。POSIX のビルド記録は0600、端末レジストリと候補一覧へのトークン出力は0件とする。
- **NF-002**: 認証失敗時に他のビルドの資格情報を試す回数は0回とする。

## 依存仕様

[Player 共通](runtime-player.md) と [Player Builds](../tools/tools-player-builds.md) に従う。

## 変更履歴

- v1 r1（2026-12-14）[実装計画とオーナー決定 #595](https://github.com/akiojin/unity-cli/issues/595#issuecomment-7647618749) の Android 部分を転記。FR-001〜003、AC-001〜003、NF-001〜002 は転記時に付番。
