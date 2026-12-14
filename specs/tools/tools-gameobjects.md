---
id: tools-gameobjects
title: "GameObjects"
area: tools
version: 1
revision: 1
status: current
depends_on: [architecture]
issues: [673]
supersedes_issues: []
---

## 目的と対象範囲

シーン内のオブジェクトの作成、検索、変更、削除を扱う。

## 対象外

Prefab アセットの変更。

## 用語

path は単一の対象、paths は複数の対象を表す。

## 振る舞い

| Tool                     | Description                          |
| ------------------------ | ------------------------------------ |
| `create_gameobject`      | Create a new GameObject              |
| `delete_gameobject`      | Delete a GameObject                  |
| `find_gameobject`        | Find GameObjects by name or criteria |
| `get_hierarchy`          | Get scene hierarchy tree             |
| `modify_gameobject`      | Modify GameObject properties         |
| `get_gameobject_details` | Get detailed GameObject info         |

## 機能要件

- **FR-001**: 「振る舞い」表の各ツールを `GameObjects` カテゴリで公開し、記載した操作を提供する。
- **FR-002**: `delete_gameobject` には path または paths が必要となる。

## 受け入れ基準

- **AC-001**: Editor 向け組み込みツールを `unity-cli tool list --category gameobjects` で絞り込むと、「振る舞い」表の6件が重複なく一致する。
- **AC-002**: 既存のオブジェクトに対し path と paths の両方を省略して `delete_gameobject` を要求すると、入力検証に失敗する。

## 非機能要件

- **NF-001**: 対象未指定の削除要求の前後で、削除されたオブジェクトは0件とする。

## 依存仕様

- [architecture](../core/architecture.md) の CLI と実行先の責務分担に従う。

## 変更履歴

- v1 r1（2026-12-14、[#673](https://github.com/akiojin/unity-cli/issues/673)）旧 [Tool Catalog / GameObjects](https://github.com/akiojin/unity-cli/blob/85d7966ac7e320377dbe2bcadbd22925d2224b6b/docs/tools.md#L156-L165) から移行。FR-001〜002、AC-001〜002、NF-001 は転記時に付番。
