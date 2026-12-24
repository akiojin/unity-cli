---
id: tools-scenes
title: "Scenes"
area: tools
version: 1
revision: 1
status: current
depends_on: [architecture]
issues: [673]
supersedes_issues: []
---

## 目的と対象範囲

シーンの保存・読み込みとベイクを扱う。

## 対象外

プロジェクトのビルド。

## 用語

jobId はベイクの識別子。

## 振る舞い

| Tool | Description |
| ---- | ----------- |
| `create_scene` | Create a new scene |
| `get_scene_info` | Get scene metadata |
| `list_scenes` | List all scenes |
| `load_scene` | Load a scene |
| `save_scene` | Save the current scene |
| `start_scene_bake` | Start Lighting, legacy NavMesh, NavMeshSurface, or Occlusion baking |
| `get_scene_bake_status` | Poll bake progress, terminal failure, and verified saved artifacts |

## 機能要件

- **FR-001**: 「振る舞い」表の各ツールを `Scenes` カテゴリで公開し、記載した操作を提供する。
- **FR-002**: `load_scene` には `scenePath` と `sceneName` の一方だけを指定する。ベイク完了時は出力を検証する。

### 契約の詳細

Use `start_scene_bake` with a `target` of `lighting`, `navmesh-legacy`,
`navmesh-surface`, or `occlusion`, and the saved active `scenePath`. Save scene
edits first and load only the target scene. Surface baking additionally requires
`surfacePath`, the hierarchy path of a GameObject with a NavMeshSurface component
from `com.unity.ai.navigation`.
Use a single navigation backend in a scene: mixed legacy data and Surface data
are rejected so that an older NavMesh cannot make a new bake appear usable.

Starting a job is not completion. Poll the returned `jobId` until `status` is
`succeeded` or `failed`. A successful job reports saved `artifacts` and verification
results; failure reports a reason/code, including missing output. Lighting verifies
lightmaps and scene lighting data; NavMesh verifies generated data and navigation
queries; Occlusion verifies saved data assigned to the scene. Each response identifies
the selected backend and Unity version. Jobs are exclusive, and interruption by an
assembly reload is a failure. Keep the target scene loaded while a job runs.

## 受け入れ基準

- **AC-001**: Editor 向け組み込みツールを `unity-cli tool list --category scenes` で絞り込むと、「振る舞い」表の7件が重複なく一致する。
- **AC-002**: 保存済みの単一シーンでベイクを開始し、同じ `jobId` で `get_scene_bake_status` を照会すると、成功時に保存済み artifacts と検証結果、失敗時に理由が返る。`load_scene` は `scenePath` と `sceneName` を同時に指定すると失敗する。

## 非機能要件

- **NF-001**: ベイク中に別のベイクを要求しても、同時実行数は最大1件とする。

## 依存仕様

- [architecture](../core/architecture.md) の CLI と実行先の責務分担に従う。

## 変更履歴

- v1 r1（2026-12-14、[#673](https://github.com/akiojin/unity-cli/issues/673)）旧 [Tool Catalog / Scenes](https://github.com/akiojin/unity-cli/blob/85d7966ac7e320377dbe2bcadbd22925d2224b6b/docs/tools.md#L116-L126) から移行。FR-001〜002、AC-001〜002、NF-001 は転記時に付番。
