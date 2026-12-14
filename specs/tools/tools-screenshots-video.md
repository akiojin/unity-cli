---
id: tools-screenshots-video
title: "Screenshots & Video"
area: tools
version: 1
revision: 1
status: current
depends_on: [architecture]
issues: [673]
supersedes_issues: []
---

## 目的と対象範囲

画面取得、画像解析と動画記録を扱う。

## 対象外

Recorder パッケージ自体の導入。

## 用語

Game フレームは UI 合成後の画面。

## 振る舞い

| Tool                   | Description              |
| ---------------------- | ------------------------ |
| `analyze_screenshot`   | Analyze a screenshot     |
| `capture_screenshot`   | Capture a screenshot     |
| `capture_video_start`  | Start video capture      |
| `capture_video_status` | Get video capture status |
| `capture_video_stop`   | Stop video capture       |

## 機能要件

- **FR-001**: 「振る舞い」表の各ツールを `Screenshots & Video` カテゴリで公開し、記載した操作を提供する。
- **FR-002**: Game の UI 込み取得とカメラのみの取得を区別する。Recorder 4.0 以上がない場合の動画コマンドは `RECORDER_PACKAGE_MISSING` を返す。

### 契約の詳細

For `captureMode: "game"`, `includeUI: true` (the default) captures the final
Game frame, including UI Toolkit and Screen Space Overlay canvases, in Edit or
Play mode. Focus the Game View first. The bridge does not change focus or fall
back to camera-only rendering: it returns `GAME_VIEW_NOT_FOCUSED` if the Game
View is not focused, `GAME_CAPTURE_UNAVAILABLE` if graphics/capture is unavailable,
`GAME_CAPTURE_BUSY` for overlapping requests, or `GAME_CAPTURE_TIMEOUT` if no
completed frame arrives within five seconds. Requested `width` / `height` resize
the complete frame; omitted dimensions use the native Game resolution.

Use `includeUI: false` for the existing camera-only capture. It excludes UI
Toolkit and Screen Space Overlay canvases; camera/world-space content keeps
its existing rendering behavior. `scene`, `explorer`, and `window` modes are
unchanged.

When the Editor accepts `capture_screenshot` but does not answer before
`--timeout-ms` (for example, its main thread is blocked by a modal dialog such
as a save prompt or the API Updater), the CLI captures the whole desktop
instead and saves it to `<project>/.unity/capture/image_os_<millis>.png`
(the temp directory outside a Unity project). The result carries
`"fallback": "os"`, `fallbackTool`, and a `note` explaining why.

- macOS: `screencapture` (grant Screen Recording to the terminal, otherwise
  only the wallpaper is captured)
- Windows: PowerShell + GDI (`Graphics.CopyFromScreen`)
- Linux: `grim` / `gnome-screenshot` / `spectacle` on Wayland, `import` /
  `scrot` / `maim` on X11 (first available wins)

Pass `"osFallback": false` to receive the timeout error instead. The flag is
handled by the CLI and never sent to the bridge.

## 受け入れ基準

- **AC-001**: Editor 向け組み込みツールを `unity-cli tool list --category screenshots-video` で絞り込むと、「振る舞い」表の5件が重複なく一致する。
- **AC-002**: Game View が非フォーカスのとき game で `includeUI`:true を指定すると `GAME_VIEW_NOT_FOCUSED` となり、カメラ画像に置き換わらない。

## 非機能要件

- **NF-001**: UI 込みの Game 取得で完成フレームが5秒以内に届かないとき、Bridge は `GAME_CAPTURE_TIMEOUT` を返す。

## 依存仕様

- [architecture](../core/architecture.md) の CLI と実行先の責務分担に従う。

## 変更履歴

- v1 r1（2026-12-14、[#673](https://github.com/akiojin/unity-cli/issues/673)）旧 [Tool Catalog / Screenshots & Video](https://github.com/akiojin/unity-cli/blob/85d7966ac7e320377dbe2bcadbd22925d2224b6b/docs/tools.md#L603-L618) から移行。FR-001〜002、AC-001〜002、NF-001 は転記時に付番。
