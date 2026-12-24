---
id: tools-ui
title: "UI"
area: tools
version: 1
revision: 1
status: current
depends_on: [architecture]
issues: [673]
supersedes_issues: []
---

## 目的と対象範囲

UI 要素の検索、状態取得、クリックと値の設定を扱う。

## 対象外

入力アクションの定義。

## 用語

要素は検索や操作の対象となる UI 部品。

## 振る舞い

| Tool                   | Description                  |
| ---------------------- | ---------------------------- |
| `click_ui_element`     | Click a UI element           |
| `find_ui_elements`     | Find UI elements by criteria |
| `get_ui_element_state` | Get UI element state         |
| `set_ui_element_value` | Set UI element value         |
| `simulate_ui_input`    | Simulate UI input events     |

## 機能要件

- **FR-001**: 「振る舞い」表の各ツールを `UI` カテゴリで公開し、記載した操作を提供する。
- **FR-002**: 検索条件に合う要素を取得し、状態の照会と入力操作を区別する。

## 受け入れ基準

- **AC-001**: Editor 向け組み込みツールを `unity-cli tool list --category ui` で絞り込むと、「振る舞い」表の5件が重複なく一致する。
- **AC-002**: 既知の値を持つ要素を `find_ui_elements` で特定して `get_ui_element_state` を呼ぶと、その要素の現在の状態を取得できる。

## 非機能要件

- **NF-001**: 検索と状態照会だけを行った前後で、ツールによる UI 要素の値の変更は0件とする。

## 依存仕様

- [architecture](../core/architecture.md) の CLI と実行先の責務分担に従う。

## 変更履歴

- v1 r1（2026-12-14、[#673](https://github.com/akiojin/unity-cli/issues/673)）旧 [Tool Catalog / UI](https://github.com/akiojin/unity-cli/blob/85d7966ac7e320377dbe2bcadbd22925d2224b6b/docs/tools.md#L441-L449) から移行。FR-001〜002、AC-001〜002、NF-001 は転記時に付番。
