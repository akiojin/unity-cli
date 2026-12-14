---
id: tools-animator
title: "Animator"
area: tools
version: 1
revision: 1
status: current
depends_on: [architecture]
issues: [673]
supersedes_issues: []
---

## 目的と対象範囲

アニメーションの作成、数値カーブの編集、再生状態の取得を扱う。

## 対象外

インポートされたモデルのクリップ編集。

## 用語

binding はパス、コンポーネント、プロパティの組。

## 振る舞い

| Tool                         | Description                                                                        |
| ---------------------------- | ---------------------------------------------------------------------------------- |
| `create_animator_controller` | Create an AnimatorController asset with parameters, states, and transitions        |
| `create_animation_clip`      | Create an AnimationClip asset from sprite frames with frame rate and loop settings |
| `get_animation_curves`       | Read numeric bindings, keys and tangents; identify object-reference bindings       |
| `edit_animation_curve`       | Set, upsert or remove numeric keys for one validated binding                       |
| `get_animator_runtime_info`  | Get Animator runtime info                                                          |
| `get_animator_state`         | Get current Animator state                                                         |

## 機能要件

- **FR-001**: 「振る舞い」表の各ツールを `Animator` カテゴリで公開し、記載した操作を提供する。
- **FR-002**: 独立した .anim の数値カーブを編集し、オブジェクト参照は取得時に区別する。

### 契約の詳細

`get_animation_curves` takes `clipPath` and an optional exact `binding` filter
(`path`, `component`, `property`). It returns numeric curves with keys and tangent
modes, and a separate `objectReferenceBindings` list. Infinite Constant tangents
are represented as JSON `null`; their mode remains `Constant`.

`edit_animation_curve` requires a real GameObject instance ID in `animationRoot`
and a binding relative to that root. Component names are fully qualified;
properties use Unity's serialized names. Transform `localPosition`,
`localRotation` and `localScale` aliases map to their `m_` names.

`set` replaces only
the selected curve. `upsert_keys` changes/adds exact key times on an existing
curve. `remove_keys` takes a nonempty `times` array; `remove_curve` deletes the
binding. Only `set` with `createIfMissing:true` creates a missing clip.

New keys default to Linear. Each key may specify `leftTangentMode` and
`rightTangentMode` as Linear, Constant, Auto, ClampedAuto or Free; omitted settings
on existing keys are retained. Free tangents use finite `inTangent`/`outTangent`
values (zero for a new key when omitted). Time must be finite, nonnegative and
unique after conversion to Unity's float precision; values and supplied tangents
must be finite. Missing removal times are errors. Editing requires a writable
standalone `.anim` under `Assets/`, outside Play Mode. Imported model clips,
object-reference, boolean/enum and discrete bindings are rejected. Unspecified
bindings, events and clip settings are preserved.

## 受け入れ基準

- **AC-001**: Editor 向け組み込みツールを `unity-cli tool list --category animator` で絞り込むと、「振る舞い」表の6件が重複なく一致する。
- **AC-002**: Edit Mode で書き込み可能なクリップの1つの binding に set を行い、`get_animation_curves` で再取得すると指定したキーを確認できる。

## 非機能要件

- **NF-001**: 1つのカーブを置換した前後で、指定外の binding、イベント、クリップ設定の変更は0件とする。

## 依存仕様

- [architecture](../core/architecture.md) の CLI と実行先の責務分担に従う。

## 変更履歴

- v1 r1（2026-12-14、[#673](https://github.com/akiojin/unity-cli/issues/673)）旧 [Tool Catalog / Animator](https://github.com/akiojin/unity-cli/blob/85d7966ac7e320377dbe2bcadbd22925d2224b6b/docs/tools.md#L181-L190) から移行。FR-001〜002、AC-001〜002、NF-001 は転記時に付番。
