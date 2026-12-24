---
id: tools-playback-testing
title: "Playback & Testing"
area: tools
version: 2
revision: 1
status: current
depends_on: [architecture, frame-replay]
issues: [673, 682]
supersedes_issues: []
---

## 目的と対象範囲

Play Mode の制御とテストの実行・結果取得を扱う。

## 対象外

ビルドジョブの制御。

## 用語

Domain Reload はスクリプトの実行ドメインの再読み込み。

## 振る舞い

| Tool              | Description                                           |
| ----------------- | ----------------------------------------------------- |
| `pause_game`      | Pause Play mode                                       |
| `play_game`       | Enter Play mode                                       |
| `step_game`       | Advance paused Play mode by an exact number of frames |
| `stop_game`       | Exit Play mode                                        |
| `get_test_status` | Get test run status                                   |
| `run_tests`       | Run EditMode/PlayMode tests                           |

## 機能要件

- **FR-001**: 「振る舞い」表の各ツールを `Playback & Testing` カテゴリで公開し、記載した操作を提供する。
- **FR-002**: Edit Mode からテストを開始して再読み込み後も実行結果を取得できるようにする。
- **FR-003**: `step_game` は [frame-replay](../player/frame-replay.md) の FR-006 に従い、ポーズ中の Play Mode を指定フレーム数だけ進める。

### 契約の詳細

Domain Reload may remain enabled in Enter Play Mode Settings. Start tests from
Edit Mode; the bridge persists and recovers the result across the reload. Poll
status until complete, including results, and inspect passed/failed counts. A
temporary disconnect during reload is not a failed test; reconnect and query status
instead of submitting a duplicate test run.

## 受け入れ基準

- **AC-001**: Editor 向け組み込みツールを `unity-cli tool list --category playback-testing` で絞り込むと、「振る舞い」表の6件が重複なく一致する。
- **AC-002**: Domain Reload 有効時に PlayMode テストを開始し、再接続後に `get_test_status` で結果を要求すると完了後に成功数と失敗数を確認できる。

## 非機能要件

- **NF-001**: 1回のテスト開始後に再読み込みと状態照会を行っても、状態照会による追加のテスト実行は0回とする。

## 依存仕様

- [architecture](../core/architecture.md) の CLI と実行先の責務分担に従う。

## 変更履歴

- v2 r1（2026-12-23、[#682](https://github.com/akiojin/unity-cli/issues/682)）`step_game` を追加。FR-003 を新設し、AC-001 の件数を6件に更新。
- v1 r1（2026-12-14、[#673](https://github.com/akiojin/unity-cli/issues/673)）旧 [Tool Catalog / Playback & Testing](https://github.com/akiojin/unity-cli/blob/85d7966ac7e320377dbe2bcadbd22925d2224b6b/docs/tools.md#L451-L459) から移行。FR-001〜002、AC-001〜002、NF-001 は転記時に付番。
