---
id: tools-profiler
title: "Profiler"
area: tools
version: 1
revision: 1
status: current
depends_on: [architecture]
issues: [673]
supersedes_issues: []
---

## 目的と対象範囲

プロファイラーの記録、状態取得とメトリクス取得を扱う。

## 対象外

映像の収録。

## 用語

キャプチャはプロファイラーの記録区間。

## 振る舞い

| Tool                   | Description            |
| ---------------------- | ---------------------- |
| `profiler_get_metrics` | Get profiler metrics   |
| `profiler_start`       | Start profiler capture |
| `profiler_status`      | Get profiler status    |
| `profiler_stop`        | Stop profiler capture  |

## 機能要件

- **FR-001**: 「振る舞い」表の各ツールを `Profiler` カテゴリで公開し、記載した操作を提供する。
- **FR-002**: 記録の開始と停止から独立して状態と指標を取得できるようにする。

## 受け入れ基準

- **AC-001**: Editor 向け組み込みツールを `unity-cli tool list --category profiler` で絞り込むと、「振る舞い」表の4件が重複なく一致する。
- **AC-002**: 記録可能な Editor で `profiler_start` が成功した後に `profiler_status` を照会すると記録中を確認でき、`profiler_stop` 成功後には停止を確認できる。

## 非機能要件

- **NF-001**: 記録中に `profiler_status` を1回呼んだとき、照会による記録の停止は0回とする。

## 依存仕様

- [architecture](../core/architecture.md) の CLI と実行先の責務分担に従う。

## 変更履歴

- v1 r1（2026-12-14、[#673](https://github.com/akiojin/unity-cli/issues/673)）旧 [Tool Catalog / Profiler](https://github.com/akiojin/unity-cli/blob/85d7966ac7e320377dbe2bcadbd22925d2224b6b/docs/tools.md#L522-L529) から移行。FR-001〜002、AC-001〜002、NF-001 は転記時に付番。
