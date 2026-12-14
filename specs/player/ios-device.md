---
id: ios-device
title: iOS Development Player の署名と USB 接続
area: player
version: 1
revision: 1
status: current
depends_on: [runtime-player]
issues: [595, 673]
supersedes_issues: []
---

## 目的と対象範囲

Mac で署名した iOS Development Player を、ホストから USB 経由で操作する。署名付きアプリの生成、認証情報の照合、接続経路、観測結果の解釈を規定する。[利用手順](../../README.md#ios-development-player-over-usb)はルート README に置く。

## 対象外

製品 CLI によるアプリのインストール・起動、端末のペアリング操作、ネットワーク経由の自動接続、Android 転送、Release Player の操作。E2E スクリプトは検証用にインストールと起動を行う。

## 用語

- **ビルド記録**は署名成功後にホストで保持する、Bundle Identifier とプロジェクトパスの組に対応する認証情報とメタデータ。
- **観測記録**は USB シリアルごとの接続結果。端末の現在の実行状態を保証しない。
- **転送**は usbmuxd を通してホストから端末アプリの loopback リスナーに接続する経路。CoreDevice のネットワークトンネルとは区別する。

## 振る舞い

Editor が Xcode プロジェクトを出力し、署名を検証したアプリを生成する。インストールして前面で起動した後、CLI は USB 端末と対応するビルドを一意に選び、認証付き `ping` で到達性を判定する。Player のツール一覧と実行規則は [runtime-player](runtime-player.md) に従う。

## 機能要件

- **FR-001**: `build_player` の iOS 対象には、iOS Build Support、Xcode、アクティブな iOS ターゲット、保存済みシーン、Bundle Identifier、開発チームを使用する。専用の新規または空のディレクトリに絶対パスで出力する。隣接する Xcode 出力から共有スキームを選び、自動プロビジョニングでビルドし、プロファイルと署名を確認して `.app` を返す。
- **FR-002**: Development と `UNITY_CLI_RUNTIME` の両条件が揃う場合にビルドごとの認証情報をスタンプに埋め込む。本体アセンブリが欠けた場合は失敗とする。エクスポート単独や署名失敗時には既存記録を更新しない。
- **FR-003**: `devices` で USB 接続と過去の観測を区別する。`--target device` で1台を選び、`--device` または `UNITY_CLI_DEVICE` でシリアルを指定できる。端末指定は device 対象を含意する。host・port を明示した場合は自動転送を行わない。
- **FR-004**: macOS では `devicectl` のペアリング情報を補助的に使う。明示的な `unpaired` は未信頼として接続を止める。取得不能・不一致は `unknown` とし、認証付き ping で別途判定する。
- **FR-005**: `--project-path` または `UNITY_PROJECT_ROOT` があれば正規化したパスの完全一致を要求する。省略時は作業ディレクトリを含む最深のプロジェクトを優先し、該当しなければ全記録から一意に選べる場合だけ採用する。
- **FR-006**: 呼び出しごとにローカル転送を作り、認証済みの Player 応答を確認して利用し、終了時に解放する。接続拒否時に次の候補ポートを試す。認証失敗時には別記録のトークンを試さない。
- **FR-007**: 端末ごとに直近の観測を保存する。`devices forget` は選択した観測だけを削除する。`--target device doctor` でホスト側の転送経路を診断できる。

## 受け入れ基準

[移行元の手順書](https://github.com/akiojin/unity-cli/blob/e83c7ff2d5c1ea0239b1e44f7388698c89c22427/docs/ios-device.md)には旧 AC 番号がない。以下はすべて転記時に付番した。括弧内は移行元の節名。

- **AC-001**: 正常な開発ビルドで署名済みアプリと対応する記録を得る。署名に失敗した場合、成功を返さず、前回の資格情報を保持する（Build and install）。
- **AC-002**: USB 接続された対象を選び、前面のアプリで認証済み Player pong、Player 専用のツール一覧、起動シーンの階層を取得できる。Editor 専用のツールは公開されない（Build and install、Repeatable checks）。
- **AC-003**: USB 端末が複数ならシリアルの指定を求める。ネットワークトンネルしかない場合と、過去の記録だけがある場合は USB 接続済みと判定しない（Selection and security）。
- **AC-004**: 同一 Bundle Identifier を別プロジェクトでビルドしても記録が共存する。一意に選べない場合は `AMBIGUOUS_BUILD` とパス・時刻を返し、明示パスが一致しない場合は他の候補へ切り替えない（Selection and security）。
- **AC-005**: 同じプロジェクトで再ビルドすると、新しい記録で旧アプリへの要求は `UNAUTHORIZED` となり、新しいアプリのインストール後に成功する。再署名だけでは埋め込みトークンは変わらない（Selection and security、Repeatable checks）。
- **AC-006**: 下表の各観測を対応する状態に分類する。情報取得不能時も ping が成功すれば `ready` になる。タイムアウト後の再試行で応答が戻れば状態を更新する（Interpreting a connection attempt）。
- **AC-007**: 端末の観測を削除してもビルド記録と他の端末の観測を保持する（Selection and security）。
- **AC-008**: 実機 E2E は該当端末がない場合に理由を示してスキップする。Unix の模擬 USB 試験は端末なしで資格情報の選択、転送、認証、観測保存を確認できる（Repeatable checks）。

## 非機能要件

- **NF-001**: 開発ビルドごとに32バイトの暗号学的乱数を生成する。Mac のビルド記録は初回作成・更新時ともに `0600`。成功時と失敗時に観測記録、候補、CLI 出力、ログを調べ、平文トークンの出現を0件とする。アプリとビルド出力からの抽出は防げない。
- **NF-002**: 既定ポート6400から上限6420まで、全接続が拒否される場合の候補数は最大21。コマンド終了後にその呼び出しの中継リスナーが残る件数は0とする。
- **NF-003**: トークン不一致を返すアプリに対し、他のビルド記録による再認証試行は0回とする。新しい記録に置き換えても旧アプリ内の既存トークン自体は失効しない。

## 設計

ビルド記録は `~/.unity-cli/builds`、端末観測は `~/.unity-cli/devices` に置く。前者を変更する場合は Editor と CLI の `UNITY_CLI_BUILDS_DIR` を一致させる。後者は CLI の `UNITY_CLI_DEVICES_DIR` で変更する。

| 観測 | 状態 | 解釈 |
| --- | --- | --- |
| 認証した Player pong | `ready` | 今回の到達を確認 |
| 全候補が接続拒否 | `not-running` | 未インストールと未起動は区別できない |
| 接続または ping が期限切れ | `unresponsive` | サスペンドの可能性。終了とは断定しない |
| USB 不在または転送不能 | `unreachable` | ケーブルまたはホストの転送サービスを確認 |
| 明示的な未ペアリング | `unreachable` | ロック解除とコンピュータへの信頼を案内 |
| 認証拒否 | `unreachable` | プロジェクトとインストールしたビルドの一致を確認 |

## 依存仕様

[runtime-player](runtime-player.md) の同梱条件、Player の要求認証、ツールと配布境界に依存する。Standalone のプロセス単位の認証情報とローカル発見は、本仕様のビルド記録と USB 発見に置き換わる。

## 変更履歴

- v1 r1（2026-12-14、[#673 の移行元訂正](https://github.com/akiojin/unity-cli/issues/673#issuecomment-7690476465)）`docs/ios-device.md` の4節を FR-001〜007、AC-001〜008、NF-001〜003 に整理。[#595](https://github.com/akiojin/unity-cli/issues/595) の決定事項と [PR #671](https://github.com/akiojin/unity-cli/pull/671) の署名・認証条件を反映。実機・版別の[検証記録](https://github.com/akiojin/unity-cli/issues/595#issuecomment-7686123733)は適合状況の証跡として扱う。
