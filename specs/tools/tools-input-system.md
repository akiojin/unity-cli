---
id: tools-input-system
title: "Input System"
area: tools
version: 1
revision: 1
status: current
depends_on: [architecture]
issues: [673]
supersedes_issues: []
---

## 目的と対象範囲

アクション定義、仮想デバイス入力と状態取得を扱う。

## 対象外

UI 要素の検索。

## 用語

軸値はスティック各軸の処理済みの値。

## 振る舞い

| Tool                          | Description                        |
| ----------------------------- | ---------------------------------- |
| `add_input_action`            | Add an Input Action                |
| `create_action_map`           | Create an Action Map               |
| `remove_action_map`           | Remove an Action Map               |
| `remove_input_action`         | Remove an Input Action             |
| `analyze_input_actions_asset` | Analyze Input Actions asset        |
| `get_input_actions_state`     | Inspect Input Actions structure    |
| `add_input_binding`           | Add an Input Binding               |
| `create_composite_binding`    | Create a composite binding         |
| `remove_input_binding`        | Remove an Input Binding            |
| `remove_all_bindings`         | Remove all bindings from an action |
| `manage_control_schemes`      | Manage control schemes             |
| `input_gamepad`               | Simulate gamepad input             |
| `input_keyboard`              | Simulate keyboard input            |
| `input_mouse`                 | Simulate mouse input               |
| `input_touch`                 | Simulate touch input               |
| `create_input_sequence`       | Create an input sequence           |
| `get_current_input_state`     | Get current input device state     |

## 機能要件

- **FR-001**: 「振る舞い」表の各ツールを `Input System` カテゴリで公開し、記載した操作を提供する。
- **FR-002**: `input_keyboard` は action または actions を必要とする。ゲームパッドは各軸を独立に補正する。

### 契約の詳細

For `input_gamepad` with `action: "stick"`, `x` and `y` are **processed
individual axis values**, clamped independently to `[-1, 1]`. On the standard
Gamepad layout, `leftStick.x.ReadValue()` / `leftStick.y.ReadValue()` (or the
right-stick equivalents) match those values, including single-axis input.
The bridge compensates once for the axis deadzone using the current Input
System `defaultDeadzoneMin` / `defaultDeadzoneMax` settings. The response and
simulated-state snapshot also use the clamped values.

`stick.ReadUnprocessedValue()` returns the compensated device values, not the
requested values. `stick.ReadValue()` applies Unity's radial stick deadzone,
so its Vector2 components can differ from the individual axis readings on
diagonals. For example, `(1, 1)` gives individual axes `(1, 1)` while the
Vector2 is approximately `(0.7071, 0.7071)`. Custom control/action processors
can further change readings and are not inverted by this command.

## 受け入れ基準

- **AC-001**: Editor 向け組み込みツールを `unity-cli tool list --category input-system` で絞り込むと、「振る舞い」表の17件が重複なく一致する。
- **AC-002**: 標準 Gamepad で stick に (1, 1) を入力すると各軸の ReadValue と応答はともに (1, 1) になる。

## 非機能要件

- **NF-001**: 標準レイアウトで stick を入力したとき、個々の軸値は −1 以上1以下で、軸デッドゾーンの補正は1回とする。

## 依存仕様

- [architecture](../core/architecture.md) の CLI と実行先の責務分担に従う。

## 変更履歴

- v1 r1（2026-12-14、[#673](https://github.com/akiojin/unity-cli/issues/673)）旧 [Tool Catalog / Input System](https://github.com/akiojin/unity-cli/blob/85d7966ac7e320377dbe2bcadbd22925d2224b6b/docs/tools.md#L404-L424) から移行。FR-001〜002、AC-001〜002、NF-001 は転記時に付番。
