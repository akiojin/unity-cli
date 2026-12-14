---
id: tools-assets
title: "Assets"
area: tools
version: 1
revision: 1
status: current
depends_on: [architecture]
issues: [673]
supersedes_issues: []
---

## 目的と対象範囲

アセットの分析、作成、インポート設定とオーディオ編集を扱う。

## 対象外

Addressables のビルド。

## 用語

AudioImporter は音声アセットのインポート設定を管理する。

## 振る舞い

| Tool                           | Description                                                    |
| ------------------------------ | -------------------------------------------------------------- |
| `analyze_scene_contents`       | Analyze scene asset contents                                   |
| `manage_asset_database`        | Manage AssetDatabase operations                                |
| `analyze_asset_dependencies`   | Analyze asset dependency graph                                 |
| `manage_asset_import_settings` | Manage asset import settings                                   |
| `manage_audio_mixer`           | Create/read AudioMixers, groups and exposed Volume parameters  |
| `create_sprite_atlas`          | Create a SpriteAtlas asset with packables and packing settings |
| `create_material`              | Create a new Material                                          |
| `modify_material`              | Modify Material properties                                     |
| `refresh_assets`               | Refresh the AssetDatabase                                      |

## 機能要件

- **FR-001**: 「振る舞い」表の各ツールを `Assets` カテゴリで公開し、記載した操作を提供する。
- **FR-002**: 音声の変更値は一括検証し、既定の設定へ反映して再インポートする。

### 契約の詳細

`manage_audio_mixer` uses an existing `Assets/` folder and a `.mixer` asset path.
Mutations require Edit Mode; existing assets are never overwritten. Group paths
are exact hierarchy paths, starting at `Master`. Duplicate sibling groups,
duplicate exposed names, and exposing the same parameter twice return errors.

Every successful action returns `assetPath`, `groups` (`name`, `path`,
`parentPath`) and `exposedParameters` (`name`, `guid`, `groupPath`, `parameter`).
Only group `Volume` can be exposed by this tool. Parameters exposed elsewhere
are also listed; their `groupPath` and `parameter` are null when they are not
group Volume parameters. Internal Unity audio editor APIs are isolated in the
bridge; unavailable APIs return `AUDIO_MIXER_API_ERROR`.

`manage_asset_import_settings` supports AudioImporter `modify` and `get`:
`loadType`, `compressionFormat`, `quality` (0–1), `forceToMono`,
`loadInBackground`, `ambisonic`, `sampleRateSetting`, and `sampleRateOverride`
(1–192000 Hz). Enum values use Unity's exact enum names. Settings target the
default sample settings; existing platform overrides remain independent.
All requested values are validated before assigning any importer settings,
then `SaveAndReimport` persists them.

## 受け入れ基準

- **AC-001**: Editor 向け組み込みツールを `unity-cli tool list --category assets` で絞り込むと、「振る舞い」表の9件が重複なく一致する。
- **AC-002**: 音声アセットに有効な quality と範囲外の `sampleRateOverride` を同時に指定して modify すると失敗し、get で変更前の値が返る。

## 非機能要件

- **NF-001**: 既定の音声設定を更新した前後で、既存のプラットフォーム別上書き設定の変更は0件とする。

## 依存仕様

- [architecture](../core/architecture.md) の CLI と実行先の責務分担に従う。

## 変更履歴

- v1 r1（2026-12-14、[#673](https://github.com/akiojin/unity-cli/issues/673)）旧 [Tool Catalog / Assets](https://github.com/akiojin/unity-cli/blob/85d7966ac7e320377dbe2bcadbd22925d2224b6b/docs/tools.md#L314-L326) から移行。FR-001〜002、AC-001〜002、NF-001 は転記時に付番。
