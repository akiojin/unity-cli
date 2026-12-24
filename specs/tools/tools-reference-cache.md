---
id: tools-reference-cache
title: "Reference Cache"
area: tools
version: 1
revision: 1
status: current
depends_on: [architecture]
issues: [673]
supersedes_issues: []
---

## 目的と対象範囲

UnityCsReference のローカル取得、検索、比較、整理を扱う。

## 対象外

プロジェクトの C# ソースの編集。

## 用語

スナップショットは Unity の版別に保持する参照ソース。

## 振る舞い

| Tool                          | Description                                                                                                                                  |
| ----------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------- |
| `reference_fetch`             | Shallow-clone UnityCsReference for the active Unity version into the local cache.                                                            |
| `reference_status`            | List cached UnityCsReference versions, branches, fetched-at, and disk usage.                                                                 |
| `reference_search`            | Search the cached reference source for a pattern with optional path and result limits.                                                       |
| `reference_grep`              | Grep the cached reference source line-by-line with optional file glob and context lines.                                                     |
| `reference_view`              | Display a slice of a file in the cached reference source by line range.                                                                      |
| `reference_clean`             | Remove old UnityCsReference snapshots, keeping the newest entries.                                                                           |
| `reference_find_symbol`       | Look up type / method / property definitions in the cached reference source via a per-version on-disk index.                                 |
| `reference_diff`              | Compare a symbol or path range between two cached Unity versions. Returns symbol-level hunks or `{added, removed, changed}`.                 |
| `reference_resolve_symbol_at` | Resolve the identifier at a project cursor position (`Assets/...` / `Packages/...`) to candidate reference cache entries with view excerpts. |
| `reference_embed_build`       | Build an embedding index (BGE-Small-EN, ONNX) for a cached Unity version. Writes `.unity-cli-index/embeddings.bin`.                          |
| `reference_embed_search`      | Semantic / natural-language lookup over the embedding index. Returns hits sorted by cosine similarity.                                       |

## 機能要件

- **FR-001**: 「振る舞い」表の各ツールを `Reference Cache` カテゴリで公開し、記載した操作を提供する。
- **FR-002**: 初回取得はライセンス承諾を必要とし、取得済みの版をローカルで参照する。

### 契約の詳細

The `unity-cli reference *` family provides a local read-only mirror of the
official [UnityCsReference](https://github.com/Unity-Technologies/UnityCsReference)
source. Use it when you need the canonical signature or internal
implementation of a Unity API. The cache lives under
`~/.unity/cache/UnityCsReference/<version>/` (override with
`UNITY_CLI_CACHE_ROOT`). License acceptance is mandatory before the first
fetch via `--accept-license` or `UNITY_CLI_ACCEPT_LICENSE=1`.

## 受け入れ基準

- **AC-001**: Editor 向け組み込みツールを `unity-cli tool list --category reference-cache` で絞り込むと、「振る舞い」表の11件が重複なく一致する。
- **AC-002**: 承諾済みの版を `reference_fetch` で取得し `reference_status` を呼ぶと、版、ブランチ、取得日時、ディスク使用量を確認できる。

## 非機能要件

- **NF-001**: 未承諾で初回取得を要求した場合、ダウンロードするスナップショットは0件とする。キャッシュの照会時に Editor への TCP 接続は0回とする。

## 依存仕様

- [architecture](../core/architecture.md) の CLI と実行先の責務分担に従う。

## 変更履歴

- v1 r1（2026-12-14、[#673](https://github.com/akiojin/unity-cli/issues/673)）旧 [Tool Catalog / Reference Cache](https://github.com/akiojin/unity-cli/blob/85d7966ac7e320377dbe2bcadbd22925d2224b6b/docs/tools.md#L963-L985) から移行。FR-001〜002、AC-001〜002、NF-001 は転記時に付番。
