---
id: tools-timeline
title: "Timeline"
area: tools
version: 1
revision: 1
status: current
depends_on: [architecture]
issues: [673]
supersedes_issues: []
---

## 目的と対象範囲

トラック、クリップ、ディレクターの検査と編集を扱う。

## 対象外

グループやサブトラックの編集。

## 用語

trackId は GUID と localID からなる識別子。

## 振る舞い

| Tool | Description |
| ---- | ----------- |
| `get_timeline` | Inspect a Timeline asset or PlayableDirector, tracks, clips, and bindings (read-only) |
| `manage_timeline` | Create and edit Timeline AnimationTracks, bind a director, or evaluate a time (mutating) |

## 機能要件

- **FR-001**: 「振る舞い」表の各ツールを `Timeline` カテゴリで公開し、記載した操作を提供する。
- **FR-002**: 最上位の AnimationTrack を編集し、クリップ変更前に `expectedClip` と照合する。

### 契約の詳細

`get_timeline` requires `assetPath` (a project asset path such as
`Assets/Timelines/Intro.playable`) or `directorPath` (the full hierarchy path of a
GameObject with a PlayableDirector, such as `/Root/Director`). Use full hierarchy
paths for `directorPath` and `animatorPath`; ambiguous object names are rejected.
Inspection includes unsupported tracks, while editing supports only top-level
`AnimationTrack` objects. Group tracks, subtracks, override/infinite tracks,
non-animation clips, and other track types are outside the editing scope.

`manage_timeline` accepts these actions and required parameters:

| Action | Required parameters (in addition to `action`) |
| ------ | ------------------------------------------ |
| `create_asset` | `assetPath` |
| `assign_director` | `assetPath`, `directorPath` |
| `create_track` | `assetPath`, `trackName` (`trackType` defaults to `AnimationTrack`) |
| `delete_track` | `assetPath`, `trackId` |
| `add_clip` | `assetPath`, `trackId`, `animationClipPath`, `start`, `duration` |
| `update_clip` | `assetPath`, `trackId`, `clipIndex`, `expectedClip`; provide updated `animationClipPath`, `start`, or `duration` |
| `remove_clip` | `assetPath`, `trackId`, `clipIndex`, `expectedClip` |
| `set_binding` | `directorPath`, `trackId`, `animatorPath` |
| `clear_binding` | `directorPath`, `trackId` |
| `evaluate` | `directorPath`, `time` |

Use the stable `trackId` (`GUID:localID`) returned by inspection, rather than a
track name. `clipIndex` is zero-based and may change after edits. For update and
remove operations, pass `expectedClip` with the inspected `animationClipPath`,
`start`, and `duration`; a stale index or mismatching clip snapshot is rejected.
Re-read `get_timeline` after each edit before targeting another clip.
Times are seconds: `start` and `time` must be finite and nonnegative; `duration`
must be finite and positive. Each time value, including those in `expectedClip`,
must be at most 1,000,000 seconds; larger values fail with `INVALID_TIME`.
The Unity bridge validates these constraints and
action-specific editing restrictions before mutation.

Asset changes save automatically. Editing a shared Timeline asset affects every
director using it. Director assignment and bindings mark the scene dirty; call
`save_scene` explicitly to persist scene changes. `evaluate` evaluates the
director at the requested time without entering Play Mode. Mutating Timeline
calls participate in `--dry-run` and are skipped without contacting Unity.

## 受け入れ基準

- **AC-001**: Editor 向け組み込みツールを `unity-cli tool list --category timeline` で絞り込むと、「振る舞い」表の2件が重複なく一致する。
- **AC-002**: 取得後にクリップが差し替わった状態で古い `expectedClip` を指定して `remove_clip` を実行すると、削除が拒否される。

## 非機能要件

- **NF-001**: 変更要求を --dry-run で実行した場合、Unity への送信は0回とする。

## 依存仕様

- [architecture](../core/architecture.md) の CLI と実行先の責務分担に従う。

## 変更履歴

- v1 r1（2026-12-14、[#673](https://github.com/akiojin/unity-cli/issues/673)）旧 [Tool Catalog / Timeline](https://github.com/akiojin/unity-cli/blob/85d7966ac7e320377dbe2bcadbd22925d2224b6b/docs/tools.md#L192-L197) から移行。FR-001〜002、AC-001〜002、NF-001 は転記時に付番。
