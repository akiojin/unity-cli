---
id: frame-clocks
title: フレーム検証で使う時計
area: player
version: 1
revision: 1
status: current
depends_on: [architecture]
issues: [678, 679, 680, 683]
supersedes_issues: []
---

## 目的と対象範囲

Editor の Play Mode と Development Player で、入力と観測を同じ実行内で照合する。

## 対象外

画面の物理的な表示時刻、端末間の時計同期、物理 tick・独自 tick への予約保証。後二者の予約は将来の拡張とする。

## 用語

- 描画フレームは Unity のゲームループの Time.frameCount。EditorApplication.update の呼び出し回数やディスプレイの走査回数とは区別する。
- 物理 tick は FixedUpdate の実行ごとの通番。描画1フレーム中に0回から複数回進む。
- 独自 tick はゲーム側の更新フックが通知する論理ステップ番号。進行と停止はゲームが管理する。

## 振る舞い

トレースは描画フレームごとに採取する。入力の各段階ではその時点の描画フレームと単調実時間を採取し、観測済みの物理・独自 tick を併記する。未観測の tick は欠値とし、描画番号や経過時間から換算しない。

## 機能要件

- **FR-001**: 受付、要求先、実際の状態適用、ゲーム側の消費と反応を区別する。適用は Input System のデバイス状態に変更が反映された時点とする。
- **FR-002**: P0 のフレーム予約は Dynamic 更新に限る。受付後最初の適用可能な更新の描画番号を基点とし、要求先は基点にオフセットを加えた番号とする。
- **FR-003**: 結果に検証モード（Step、Replay、Realtime Agent、Batch）を記録する。Step と高速化した Batch の結果を等速実行の証拠に流用しない。

## 受け入れ基準

- **AC-001**: ある描画フレームで物理更新を2回、次で0回実行すると、トレースは2行となり、両行の最終物理 tick は同じになる。独自更新の通知がなければ独自 tick は欠値となる。
- **AC-002**: フレーム F の受付後、最初の適用可能な更新が F+1 のとき、オフセット0の要求先は F+1。適用が F+2 に遅れれば実適用は F+2 と記録される。
- **AC-003**: Fixed、Manual、独自 tick を対象としてフレーム予約を要求すると、入力を変更せず非対応を返す。

## 非機能要件

- **NF-001**: 1描画フレーム内の複数の入力を個別に識別し、同じ描画番号でも各段階の実時間差をミリ秒単位で保持する。

## 依存仕様

[architecture](../core/architecture.md) の実行先で時計を採取する。

## 変更履歴

- v1 r1（2026-12-14）[アビサルの決定](https://github.com/akiojin/unity-cli/issues/679#issuecomment-7701696499) と [実測 #683](https://github.com/akiojin/unity-cli/issues/683) に基づき Dynamic の予約範囲を定義。FR-001〜003、AC-001〜003、NF-001 を新設。
