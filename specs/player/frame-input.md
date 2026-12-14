---
id: frame-input
title: Player の入力注入と描画フレーム予約
area: player
version: 1
revision: 1
status: current
depends_on: [frame-clocks, frame-trace, runtime-player, tools-input-system]
issues: [678, 679, 683]
supersedes_issues: []
---

## 目的と対象範囲

Development Player の標準入力注入と、Player・Editor Play Mode 共通のフレーム予約を定める。

## 対象外

旧 Input Manager への注入、物理 tick と独自 tick の予約保証、OS への入力送信。

## 用語

受付 ID は予約列の識別子。入力 ID は個別の状態変更とゲーム側の観測を結ぶ識別子。

## 振る舞い

create_input_sequence はフレーム指定時に受付 ID を即時返し、照会とキャンセルを受け付ける。Editor の既存形式では delayBetween 指定時も省略時（既定100 ms）もゲームを進めながら最終適用を待ち、従来の結果と totalDurationMs を返す。

## 機能要件

- **FR-001**: Player でキーボード、マウス、タッチ、ゲームパッドを Input System のデバイス状態経由で注入する。非対応の環境・デバイス・予約時計では明示エラーを返す。
- **FR-002**: Dynamic 更新で各オフセットに従い適用する。同一フレームの複数入力を保持し、結果には要求先、実適用、ゲーム側フックがあれば消費フレームを含める。
- **FR-003**: 受付、適用完了、遅延、取消を識別できるようにし、取り消した未適用の入力を実行しない。

## 受け入れ基準

- **AC-001**: Android と iOS の Input System 対応実機で実 CLI から4種のデバイスを操作するとゲームの通常の入力処理が各状態を読み取れる。旧 Input Manager のみなら明示的に失敗する。
- **AC-002**: 実 CLI でオフセット0、1、2を予約すると、最初の適用可能な描画番号を F としてトレースの適用番号は F、F+1、F+2 となる。受付応答で得た ID から結果を取得できる。
- **AC-003**: 実 CLI で同時入力、遅延、取消を試すと、同一番号の各入力、遅延時の要求と実適用の差、取消後の未実行を照会結果とトレースで確認できる。
- **AC-004**: [#683](https://github.com/akiojin/unity-cli/issues/683) の J キー押下・解放3組を Editor で80 ms 間隔で再実行すると、処理中に Update が進み、6件の状態遷移が別々のフレームで読める。最終適用後の応答に全結果と経過時間が含まれる。省略時にも既定間隔で同じ応答形式を保つ。

## 非機能要件

- **NF-001**: 両形式とも予約待ちで Thread.Sleep を呼ぶ回数は0回。上記の実機試験で取り消していない押下・解放の欠落は0件。

## 依存仕様

[frame-clocks](frame-clocks.md) の要求先と [frame-trace](frame-trace.md) の実適用を照合する。[runtime-player](runtime-player.md) の公開条件と [tools-input-system](../tools/tools-input-system.md) の入力契約に従う。

## 変更履歴

- v1 r1（2026-12-14）[アビサルの決定](https://github.com/akiojin/unity-cli/issues/679#issuecomment-7701696499) により Dynamic 限定と既存応答の維持を採用。FR-001〜003、AC-001〜004、NF-001 を新設。
