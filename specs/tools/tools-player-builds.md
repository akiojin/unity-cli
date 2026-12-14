---
id: tools-player-builds
title: "Player Builds"
area: tools
version: 2
revision: 1
status: current
depends_on: [architecture]
issues: [673, 595]
supersedes_issues: []
---

## 目的と対象範囲

スタンドアロン、Android と署名済み iOS Player のビルド、照会、取消を扱う。

## 対象外

端末へのインストールと起動。

## 用語

buildId はビルドジョブの識別子。

## 振る舞い

| Tool               | Description                                               |
| ------------------ | --------------------------------------------------------- |
| `build_player`     | Queue a standalone, Android or signed iOS Player build             |
| `get_build_status` | Read build status, report, and artifact paths by build ID |
| `cancel_build`     | Cancel a queued or running player build by build ID       |

## 機能要件

- **FR-001**: 「振る舞い」表の各ツールを `Player Builds` カテゴリで公開し、記載した操作を提供する。
- **FR-002**: 受付、実行中、終了を区別し、取消要求と実際の終了状態を返す。

- **FR-003**: Android は APK または AAB を出力し、成功と成果物の存在を確認してから開発用ビルド記録を更新する。

### 契約の詳細

`build_player` requires `target` (`StandaloneWindows64`, `StandaloneOSX`, `Android` or `iOS`),
`scenes` (a nonempty array of scene asset paths), and `outputPath` (the executable
or app path, for example `C:/Builds/Player/Player.exe` or `/Users/me/Builds/Player/Player.app`).
The optional `development` boolean defaults to `false`.
For iOS, use an absolute `.app` path on a Mac with Xcode and iOS Build Support.
Configure the Apple Developer Team ID in Player Settings. Unity exports into a
sibling `Xcode` directory. The build invokes xcodebuild with automatic signing
and provisioning updates, then verifies the signed device app with codesign.
Installation and launch are separate steps. Enable `UNITY_CLI_RUNTIME` for iOS
and set `development` to true to include the device bridge.
Invoke these tools through `raw` or `tool call`; no dedicated subcommand is required.

The target must already be active in the Editor and its build support module must
be installed. The Editor must not be compiling, playing, or updating assets.
The output path's parent directory must be new or empty. The tool does not switch targets,
write project or scene build settings, or overwrite existing output. Unity's build
pipeline and project build callbacks can update settings; `changedProjectSettings`
lists the changed files under `ProjectSettings/` in the completed result.
Output under Assets, Packages, ProjectSettings, Library, or symbolic-link ancestors is rejected.
Paths refer to
the **Unity Editor host**, including when the CLI runs on another machine.

The initial response returns a `buildId`. Poll `get_build_status` with the required
`buildId` string for `state` in the CLI response: `queued`, `running`, `succeeded`, `failed`,
`interrupted`, or `cancelled` (failure snapshots are in `details` on the error envelope).
The completed report includes `reportResult`, `totalErrors`,
`totalWarnings`, `errors`, `warnings`, `durationSeconds`, `outputPath`, and
`artifacts` (an array of artifact paths). A failed, interrupted, or cancelled build status produces a
non-success CLI exit; accepting a queued build does not mean the build succeeded.
`get_build_status` is read-only, including under `--dry-run`.
Report result and counts are null if Unity never produced a report. The latest
build survives Editor restart; up to 16 recent jobs are retained during a session.

`cancel_build` takes the same `buildId`. Like `get_build_status` it is answered while
a build is queued or running (every other command gets `BUILD_BUSY`).

- A `queued` build is cancelled at once: it never starts, the response reports
  `state: "cancelled"`, and the bridge accepts commands again.
- A `running` build cannot be aborted from outside, because Unity has no API for it.
  The response reports `state: "running"` with `cancelRequested: true`, and the build
  is failed at the next checkpoint Unity reaches: before the build starts, after the
  Player scripts are compiled, or before a scene is processed. Later phases (for
  example IL2CPP C++ compilation) run to the end; a build that finishes anyway keeps
  its real result. Keep polling `get_build_status`.
- A cancelled build reports `BUILD_CANCELLED` from `get_build_status`. Partial output
  may remain in the output directory; use a new directory for the next build.
- Cancelling a build that already finished changes nothing and returns its snapshot.

## 受け入れ基準

- **AC-001**: Editor 向け組み込みツールを `unity-cli tool list --category player-builds` で絞り込むと、「振る舞い」表の3件が重複なく一致する。
- **AC-002**: queued の `buildId` を `cancel_build` に渡すと cancelled になり、`get_build_status` は `BUILD_CANCELLED` を報告する。running の場合は `cancelRequested` が true になり、次のチェックポイントでの取消と、そのまま完了した場合の実結果を区別できる。

- **AC-003**: Android ターゲットで .apk または .aab を指定すると対応する形式を生成し、.app は拒否する。

## 非機能要件

- **NF-001**: 同一 Editor セッションで保持する最近のジョブは最大16件とし、再起動後も最新1件を照会できるようにする。

## 依存仕様

- [architecture](../core/architecture.md) の CLI と実行先の責務分担に従う。

## 変更履歴

- v2 r1（2026-12-14、[#595](https://github.com/akiojin/unity-cli/issues/595)）FR-001 の対象に Android を追加し、FR-003 と AC-003 を新設。

- v1 r1（2026-12-14、[#673](https://github.com/akiojin/unity-cli/issues/673)）旧 [Tool Catalog / Player Builds](https://github.com/akiojin/unity-cli/blob/85d7966ac7e320377dbe2bcadbd22925d2224b6b/docs/tools.md#L461-L467) から移行。FR-001〜002、AC-001〜002、NF-001 は転記時に付番。
