# Android フレーム観測負荷の実測

2026-12-14、[事前計画](https://github.com/akiojin/unity-cli/issues/680#issuecomment-7701827171)。
仕様は [frame-trace v1 r1](https://github.com/akiojin/unity-cli/blob/01a330ffbca0af431e74461bdad85a06b9b8eb5a/specs/player/frame-trace.md) の AC-003〜005。
RuntimeBridge は e6285bb。Unity 6000.3.30f1、Android IL2CPP arm64 Development、Samsung SCG33、SampleScene、Replay、timeScale 1、目標60 fps。

## 同じ APK での比較

各条件1回。起動後120回目の Update から600区間の単調実時間を測った。ヒッチは33.333333 ms 超。入力は仮想キーボードの J キーを10フレームごとに押下・解放し、60件のキュー投入から Update での状態確認までを測った。入力なしの遅延は未計測。記録条件では集計と転送を停止後に行った。

| 条件 | p50 ms | p95 ms | p99 ms | ヒッチ | GC | 入力 p95 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 同梱・起動なし | 16.804 | 18.312 | 19.354 | 0 | 0 | — |
| 待機のみ | 16.728 | 18.128 | 19.544 | 0 | 0 | — |
| 入力 | 16.764 | 18.008 | 18.735 | 0 | 0 | 19.247 |
| 入力と記録 | 16.766 | 18.392 | 19.237 | 0 | 0 | 18.394 |
| 入力と記録と撮影1回 | 16.759 | 18.348 | 19.047 | 1 | 0 | 18.438 |

同梱・起動なしとの差の許容上限は p50 +1 ms、p95 +2 ms、p99 +4 ms、ヒッチ +2件、GC +1回。入力遅延 p95 は入力のみから +2 ms。いずれも超過なし。ただし撮影したフレーム305のブリッジ処理は142.116 ms、306までの間隔は150.381 ms。単発の停止は p99 だけでは分からない。1端末の短い試行のため、負の差から高速化は主張しない。

記録2条件で各60件すべてが注入の次の描画フレームで適用され、同じフレームで消費された。反応フックは消費直後に置いた。これは検証用フックの計測であり、ゲームの応答性能や #679 の予約動作を示すものではない。

## 別ビルドでの比較

本体を除外して共通計測だけを残した Development APK は p50 16.737 ms、p95 18.017 ms、p99 18.972 ms、ヒッチと GC は0件。同梱・起動なしから非同梱を引いた差は順に +0.068、+0.295、+0.382 ms。ビルド種別を揃えた比較で、Release の数値への一般化はしない。

- 同梱 APK SHA-256 `515f16a5c5f4266d9e925122629efc2a35a9019ec7ef360d77d0756935cf9aff`
- 非同梱 APK SHA-256 `db213fa3fbbd07d31be12077ce218e8bb49aa8cc2fff3ee2c51694e8aa301adf`

## 再計測

1. 専用の検証プロジェクトで Input System の Dynamic 更新を使い、[TraceProbe.cs](TraceProbe.cs) を Assets にコピーする。非同梱では UNITY_CLI_RUNTIME を外し、同梱では定義する。
2. 同梱版では起動 Intent の文字列 extra `condition` に disabled、idle、input、trace、capture を順に指定する。各回アプリを終了してから起動し、前回の出力を退避する。非同梱版は nonbundled で固定する。
3. trace と capture では起動直後に start_frame_trace を Replay、予算33.333333 ms で実行する。capture で開始約5秒後に take_screenshot を1回実行する。完了ログを確認してから stop_frame_trace と get_frame_trace を実行する。
4. 各回の Application.persistentDataPath から条件名の JSON を同じディレクトリに取得し、`python3 compare.py <directory>` で分位・差・超過を出力する。[今回の集計結果](results.json) の nonbundled の差は同梱による増分を表す。

インストール済み CLI 0.22.0 で Android と Editor Play Mode の認証付き Player ping が成功した。旧 CLI は追加された組み込み名を一覧検査で拒否したため、記録と取得には認証付き Player プロトコルを直接使用した。更新 CLI の実行検証は含まない。
