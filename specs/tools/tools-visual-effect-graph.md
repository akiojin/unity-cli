---
id: tools-visual-effect-graph
title: "Visual Effect Graph"
area: tools
version: 1
revision: 1
status: current
depends_on: [architecture]
issues: [673]
supersedes_issues: []
---

## 目的と対象範囲

グラフの検査、編集、実行と SDF 生成を扱う。

## 対象外

一般のマテリアル編集。

## 用語

SDF は符号付き距離場。

## 振る舞い

| Tool | Description |
| --- | --- |
| `vfx_describe_graph` | Describe a Visual Effect Graph asset: contexts (with settings, blocks and slots), operators, exposed parameters, slot and flow links, validation + compile `errors` (on by default; `includeErrors:false` to skip), the last `compile` outcome, and canvas `layout` diagnostics (`overlapCount` / `overlaps`). Large graphs describe big: `include` keeps only the named top-level sections (counts are always kept) and `includeSlots:false` omits the slot trees that dominate the payload, flagged by `slotsOmitted` |
| `vfx_list_library` | List available Visual Effect Graph descriptors (`kind`: block, operator, context, parameter, or template) |
| `vfx_apply` | Apply an authoring mutation to a Visual Effect Graph asset. Every op response carries a `compile` summary (`success`/`exception`/`errors`/`logs`) of the recompile it triggered; pass `autoCompile:false` to skip that recompile and batch edits, then one `compile` op to flush them (its response reports `flushedDeferred`). Ops: add_block, set_block_setting, set_block_enabled, reorder_block, move_block, move_node, group_nodes, remove_group, auto_layout, compile, duplicate_block, duplicate_operator, add_context, add_operator, add_parameter, set_parameter, link_slots, set_slot_value, set_slot_space, convert_to_property, convert_to_inline, unlink_slots, set_operator_setting, add_operator_input, remove_operator_input, set_operator_operand_type, rename_operator_input, reorder_operator_input, set_context_setting, remove_block, remove_operator, remove_parameter, rename_parameter, set_parameter_category, rename_category, reorder_category, reorder_parameter, duplicate_parameter, remove_context, delete_system, set_system_name, add_custom_attribute, link_flow, unlink_flow, set_bounds, add_sticky_note, update_sticky_note, remove_sticky_note, reorder_sticky_note, set_instancing, set_initial_event_name, create_subgraph_asset, create_from_template, insert_template, designate_template |
| `vfx_runtime` | Control a VisualEffect component at runtime via its public API (ops: set_asset, set_float, set_int, set_bool, set_vector2/3/4, set_texture, set_mesh, send_event, set_initial_event_name, reinit, simulate, get_state). `simulate` advances the live sim via `VisualEffect.Simulate(deltaTime, steps)` — params `deltaTime` (0.05) and `steps` (1). |
| `vfx_bake_sdf` | Bake a Mesh asset into a Signed Distance Field Texture3D asset (programmatic SDF Bake Tool, via the public `MeshToSDFBaker`). Params: `meshPath`, `outputPath`, `maxResolution` (64), `center`/`size` (default = mesh bounds), `signPassCount` (1), `threshold` (0.5), `sdfOffset` (0), `overwrite` (false). Requires compute shader support. |
| `vfx_settings` | Read or write VFX environment settings — ops: `get` (read all), `set` (write one named setting). `scope`: `project` (default — `ProjectSettings/VFXManager.asset`; `fixedTimeStep`, `maxDeltaTime`, `maxCapacity`, and the Object-ref plumbing `m_IndirectShader`/`m_CopyBufferShader`/`m_SortShader`/`m_StripUpdateShader`/`m_RuntimeResources` set by asset path, ...) or `preferences` (per-machine EditorPrefs via `UnityEditor.VFX.VFXViewPreference`; `instancingEnabled`, `displayExperimentalOperator`, `multithreadUpdateEnabled`, `allowShaderExternalization`, ...) |

## 機能要件

- **FR-001**: 「振る舞い」表の各ツールを `Visual Effect Graph` カテゴリで公開し、記載した操作を提供する。
- **FR-002**: グラフの構造を取得し、必要に応じてスロットの詳細を省く。

## 受け入れ基準

- **AC-001**: Editor 向け組み込みツールを `unity-cli tool list --category visual-effect-graph` で絞り込むと、「振る舞い」表の6件が重複なく一致する。
- **AC-002**: スロットを持つグラフに `vfx_describe_graph` を `includeSlots`:false で呼ぶと件数と `slotsOmitted` が返り、スロットツリーを含まない。

## 非機能要件

- **NF-001**: `vfx_apply` の編集で `autoCompile`:false を指定したとき、その編集が起動する自動再コンパイルは0回とする。

## 依存仕様

- [architecture](../core/architecture.md) の CLI と実行先の責務分担に従う。

## 変更履歴

- v1 r1（2026-12-14、[#673](https://github.com/akiojin/unity-cli/issues/673)）旧 [Tool Catalog / Visual Effect Graph](https://github.com/akiojin/unity-cli/blob/85d7966ac7e320377dbe2bcadbd22925d2224b6b/docs/tools.md#L328-L337) から移行。FR-001〜002、AC-001〜002、NF-001 は転記時に付番。
