---
id: tools-prefabs
title: "Prefabs"
area: tools
version: 1
revision: 1
status: current
depends_on: [architecture]
issues: [673]
supersedes_issues: []
---

## 目的と対象範囲

Prefab の作成、継承、差分操作と接続解除を扱う。

## 対象外

Play Mode での差分の書き込み。

## 用語

Variant は基底 Prefab を継承するアセット。

## 振る舞い

| Tool                      | Description                                 |
| ------------------------- | ------------------------------------------- |
| `create_prefab`           | Create a Prefab or inherited Variant        |
| `get_prefab_overrides`    | List instance overrides and apply targets   |
| `manage_prefab_overrides` | Apply or revert individual or all overrides |
| `unpack_prefab`           | Unpack outermost or all Prefab connections  |
| `exit_prefab_mode`        | Exit Prefab editing mode                    |
| `instantiate_prefab`      | Instantiate a Prefab in the scene           |
| `modify_prefab`           | Modify Prefab properties                    |
| `open_prefab`             | Open a Prefab for editing                   |
| `save_prefab`             | Save Prefab changes                         |

## 機能要件

- **FR-001**: 「振る舞い」表の各ツールを `Prefabs` カテゴリで公開し、記載した操作を提供する。
- **FR-002**: 適用先を `applyTargets` から明示し、接続解除時は解除範囲を選択する。

### 契約の詳細

Prefab inheritance and overrides:

- Variant creation uses the existing tools: `instantiate_prefab` the base, then
  pass that connected scene instance root to `create_prefab` with a new
  `prefabPath`. Unity saves it as an inherited Variant and connects that scene
  object to the Variant. Do not unpack the source first. Base asset edits
  propagate to fields that the Variant does not override. Keep `overwrite`
  unset to protect existing destinations.
- `get_prefab_overrides` takes a scene instance root `gameObjectPath`, including
  inactive objects. The JSON contains `properties` (`instanceId`, `propertyPath`,
  `propertyType`, `isDefaultOverride`), `objects`, `addedComponents`,
  `removedComponents` (`instanceId` of the containing object, `assetComponentId`,
  `type`, `assetPath`), and `applyTargets` (immediate Variant through its ancestors).
  IDs belong to the current Editor session; list again after reload or mutation.
- `manage_prefab_overrides` requires `gameObjectPath`, `action: apply|revert`, and
  `scope: all|property|object|added_component|removed_component`. Apply also requires
  `assetPath` from `applyTargets`, making the destination explicit. Individual
  scopes require `instanceId` from the listing; `property` additionally requires
  `propertyPath`, and `removed_component` requires `assetComponentId`. Revert restores
  the immediate source and does not accept `assetPath`. Applying to an ancestor
  rejects objects that exist only in a derived Variant. Whole-instance operations
  also handle added/removed GameObjects. Default root position/rotation overrides
  are not applied; individual apply rejects them as `DEFAULT_OVERRIDE`.
- `unpack_prefab` requires `gameObjectPath` and `mode: Outermost|Completely`.
  Outermost removes the selected outer connection while preserving nested Prefabs
  (and the base connection of a Variant). Completely removes every connection in
  that hierarchy. Inspect `isPartOfPrefabInstance` and `connectedObjectCount` in the
  response; a completely unpacked hierarchy reports `false` and `0`.
- Override and unpack writes require Edit Mode. Instance changes mark the scene dirty; save the
  scene to persist them. Asset apply saves the changed Prefab. Existing
  `save_prefab` remains available for Prefab Mode and immediate-source apply.

## 受け入れ基準

- **AC-001**: Editor 向け組み込みツールを `unity-cli tool list --category prefabs` で絞り込むと、「振る舞い」表の9件が重複なく一致する。
- **AC-002**: ネストしたインスタンスに `unpack_prefab` を Completely で実行すると `isPartOfPrefabInstance` が false、`connectedObjectCount` が0になる。

## 非機能要件

- **NF-001**: 既存の保存先へ overwrite を省略して Variant 作成を試みた場合、上書きは0件とする。

## 依存仕様

- [architecture](../core/architecture.md) の CLI と実行先の責務分担に従う。

## 変更履歴

- v1 r1（2026-12-14、[#673](https://github.com/akiojin/unity-cli/issues/673)）旧 [Tool Catalog / Prefabs](https://github.com/akiojin/unity-cli/blob/85d7966ac7e320377dbe2bcadbd22925d2224b6b/docs/tools.md#L250-L262) から移行。FR-001〜002、AC-001〜002、NF-001 は転記時に付番。
