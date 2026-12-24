# フレーム同期入力の検証

2026-12-15、[frame-input v2 r1](../../../specs/player/frame-input.md)、Bridge b78d02d、Unity 6000.3.30f1、インストール済みの unity-cli 0.22.0 を使用した。worktree でビルドした CLI は使用していない。

## Editor の既存形式

Play Mode で実 CLI の raw create_input_sequence に J キーの press と release を3組渡した。Update で Keyboard.current.jKey.isPressed を読み、フレームトレースの適用記録と照合した。各行で押下と解放が順に3回ずつ観測され、応答に6件の結果が含まれた。

| delayBetween | 適用フレーム | totalDurationMs |
| --- | --- | ---: |
| 80 ms | 35, 37, 40, 42, 44, 46 | 574 |
| 省略時の100 ms | 51, 54, 58, 61, 65, 69 | 605 |
| 0 ms | 75, 76, 77, 78, 79, 80 | 236 |

最終ステップを1秒の press にすると約204 ms で押下中に応答した。押下は2550、自動解放は2575。300 ms の swipe は約127 ms で応答し、2592で開始、2593〜2602で移動、2603で終了した。状態変更ごとに別の入力 ID が記録された。

## Android の予約と取消

Samsung SCG33、IL2CPP arm64 Development、Input System の Dynamic 更新で実施した。検証用プロジェクトの Assets に [InputProbe.cs](InputProbe.cs) を配置し、UNITY_CLI_RUNTIME を有効にした。プローブはポート6417、目標60 fps を指定する。Update で4種の状態を読み取ってから消費を通知した。Replay で記録し、status の changes と get_frame_trace の inputs を入力 ID で照合した。

| オフセット | 操作 | 要求・適用・消費 | keys / mouse / pad / touch |
| ---: | --- | ---: | --- |
| 0 | J、マウス左、ゲームパッド A を押下し、タップ開始 | 236 | 1 / 1 / 1 / 1 |
| 1 | 3ボタンを解放し、タップ自動終了 | 237 | 0 / 0 / 0 / 0 |
| 2 | J を0.1秒押下 | 238 | 1 / 0 / 0 / 0 |

J は244で自動解放された。次の予約では250で J と K を押下し、別の予約で K を押下した。最初の予約を取り消すと、予定していたオフセット12000の解放は未実行のまま、254で J だけが解放された。照会とトレースに cancelRelease が1件あり、入力 ID は -14。keys は K だけを示す2だった。

## 検証範囲

0.22.0 は新しい frameOffset と Player の入力ツールを送信前に拒否するため、新形式は認証済みの Bridge 通信で確認した。遅延は PlayMode テストで Dynamic 更新の欠落を模擬した。iOS は Xcode のビルドと署名検証まで実施した。対応版の実 CLI による AC-001〜003 と iPhone 実機での確認が残る。
