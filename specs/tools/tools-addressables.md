---
id: tools-addressables
title: "Addressables"
area: tools
version: 1
revision: 1
status: current
depends_on: [architecture]
issues: [673]
supersedes_issues: []
---

## 目的と対象範囲

グループとエントリの管理、解析、コンテンツビルドを扱う。

## 対象外

Player 本体のビルド。

## 用語

targetGroupName は移動先のグループ名。

## 振る舞い

| Tool                   | Description                            |
| ---------------------- | -------------------------------------- |
| `addressables_analyze` | Analyze Addressables configuration     |
| `addressables_build`   | Build Addressables content             |
| `addressables_manage`  | Manage Addressables groups and entries |

## 機能要件

- **FR-001**: 「振る舞い」表の各ツールを `Addressables` カテゴリで公開し、記載した操作を提供する。
- **FR-002**: `addressables_manage` の `move_entry` には `targetGroupName` を必須とする。

## 受け入れ基準

- **AC-001**: Editor 向け組み込みツールを `unity-cli tool list --category addressables` で絞り込むと、「振る舞い」表の3件が重複なく一致する。
- **AC-002**: 既存エントリに対して移動先を省略した `move_entry` を要求すると引数エラーになる。

## 非機能要件

- **NF-001**: 移動先の欠落で拒否した要求の前後で、所属グループが変わるエントリは0件とする。

## 依存仕様

- [architecture](../core/architecture.md) の CLI と実行先の責務分担に従う。

## 変更履歴

- v1 r1（2026-12-14、[#673](https://github.com/akiojin/unity-cli/issues/673)）旧 [Tool Catalog / Addressables](https://github.com/akiojin/unity-cli/blob/85d7966ac7e320377dbe2bcadbd22925d2224b6b/docs/tools.md#L339-L345) から移行。FR-001〜002、AC-001〜002、NF-001 は転記時に付番。
