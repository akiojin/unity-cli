---
id: android-device
title: Android Development Player の USB 接続
area: player
version: 2
revision: 1
status: current
depends_on: [runtime-player, tools-player-builds]
issues: [595, 689]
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
  Android USB では `--device-package` と `--device-port`（端末側6400〜6420）を対で指定できる。片方のみ、範囲外、他の対象や直接接続先との併用は拒否する。明示時はインストール済みの指定パッケージに完全一致する記録だけに上記の絞り込みを適用する。0件、複数件、未起動なら認証前に停止する。
- **FR-003**: 通常は接続ごとに既存の転送を照合し、消失時に再作成する。記録済みポート、設定ポート、6400〜6420 の順で認証付き ping を行う。既知の複数アプリが起動中、または別ビルドの転送記録がある場合は ping 前に停止して対指定を案内する。forget は対象の転送と記録だけを削除する。
  明示時は1コマンド内で端末・ビルド・実ポートを固定し、指定先だけで Player の pong と版を確認する。既存記録と転送を変更せず、専用の一時転送だけを照合して成否にかかわらず解除する。通常・明示とも認証拒否後の別ポート・別資格情報への自動再試行は禁止する。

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

- v2 r1（2026-12-18）[メンテナの案B採用判断 #689](https://github.com/akiojin/unity-cli/issues/689#issuecomment-7839046310) に基づき、同居する Player の取り違えを防ぐため FR-002 の対指定と FR-003 の探索停止・一時転送を追加。信頼する開発端末で自分のアプリを選ぶ前提で、誤指定先に最初の認証要求が届く可能性は許容する。

- v1 r1（2026-12-14）[実装計画とオーナー決定 #595](https://github.com/akiojin/unity-cli/issues/595#issuecomment-7647618749) の Android 部分を転記。FR-001〜003、AC-001〜003、NF-001〜002 は転記時に付番。
