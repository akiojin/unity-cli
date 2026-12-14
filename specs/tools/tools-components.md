---
id: tools-components
title: "Components"
area: tools
version: 1
revision: 1
status: current
depends_on: [architecture]
issues: [673]
supersedes_issues: []
---

## 目的と対象範囲

コンポーネントの追加、参照、編集、削除を扱う。

## 対象外

ゲームオブジェクト自体の削除。

## 用語

フィールドはコンポーネントが保持する値。

## 振る舞い

| Tool                    | Description                        |
| ----------------------- | ---------------------------------- |
| `add_component`         | Add a component to a GameObject    |
| `set_component_field`   | Set a component field value        |
| `get_component_types`   | List available component types     |
| `list_components`       | List components on a GameObject    |
| `modify_component`      | Modify component properties        |
| `remove_component`      | Remove a component                 |
| `find_by_component`     | Find GameObjects by component type |
| `get_component_values`  | Get component field values         |
| `get_object_references` | Get object reference graph         |

## 機能要件

- **FR-001**: 「振る舞い」表の各ツールを `Components` カテゴリで公開し、記載した操作を提供する。
- **FR-002**: 対象の型、フィールド値、オブジェクト参照を取得できるようにする。

## 受け入れ基準

- **AC-001**: Editor 向け組み込みツールを `unity-cli tool list --category components` で絞り込むと、「振る舞い」表の9件が重複なく一致する。
- **AC-002**: 既知のコンポーネントを持つ対象で `list_components` を呼ぶとその型が一覧に含まれ、`get_component_values` で設定済みの値を確認できる。

## 非機能要件

- **NF-001**: 同一対象の一覧と値を照会した前後で、追加・削除されたコンポーネントは各0件とする。

## 依存仕様

- [architecture](../core/architecture.md) の CLI と実行先の責務分担に従う。

## 変更履歴

- v1 r1（2026-12-14、[#673](https://github.com/akiojin/unity-cli/issues/673)）旧 [Tool Catalog / Components](https://github.com/akiojin/unity-cli/blob/85d7966ac7e320377dbe2bcadbd22925d2224b6b/docs/tools.md#L167-L179) から移行。FR-001〜002、AC-001〜002、NF-001 は転記時に付番。
