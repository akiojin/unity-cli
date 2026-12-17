---
description: 性能ゲートの合格を確認し、Version Release ワークフローに版上げと正式公開を委ねます。
tags: [project]
---

# リリースコマンド

対象は最新の `origin/develop`。初回は `version-release.yml` が既定ブランチにも存在することを確認する。
作業ツリーで版数変更、コミット、タグ作成、crates.io 公開を行わない。

## 事前確認

```bash
git fetch origin develop --tags
PREV_TAG=$(git tag --list 'v[0-9]*' --sort=-version:refname | grep -v -- '-rc\.' | head -1)
git log --oneline "$PREV_TAG..origin/develop"
```

リリース対象に変更があること、指定された bump が patch / minor / major のいずれかであることを確認する。

## 実 Editor の性能ゲート

リリース対象のコードで release CLI をビルドし、macOS の専用 GUI プロジェクトで
2 Editor × 最前面/背景の perf スイートを実行する。ほかの Agent の GUI 操作や
重いビルド/import と時間を分ける。次の出力先は毎回未使用のパスにする。

```bash
cargo build --release --bin unity-cli
UNITY_CLI_PERF_REGRESSION_PERCENT=20 python3 scripts/e2e-matrix.py --suites perf --perf-focus both \
  --unity-cli "$PWD/target/release/unity-cli" \
  --editor /Applications/Unity/Hub/Editor/6000.3.25f1/Unity.app/Contents/MacOS/Unity \
  --editor /Applications/Unity/Hub/Editor/2022.3.62f3/Unity.app/Contents/MacOS/Unity \
  --output /tmp/unity-cli-release-perf
```

終了コード 0、`matrix.json` 全体の PASS、各 `perf.json` の 2 条件それぞれで
23 操作 × 30 サンプル以上の PASS が必須。予算は `perf-budgets.json`、履歴は
`.unity/perf/editor-ops-history.jsonl`、相対回帰しきい値は既定の 20% を使う。
同じスイートで実行する `perf-eval.json`（最前面の eval 100 回）も PASS を確認する。
しきい値の緩和・単体テスト・過去の別コードの PASS で代用しない。
FAIL または実機未実行ならここで中断し、原因を直して再計測する。
リリース PR 本文に実行コマンド・Unity 版・pass/fail 件数・ログ要約を記録する。
詳細は `docs/development.md` の Benchmark Policy を参照。

Windows で実行する場合（v0.20.0 のオーナー決定）は、同じスイートを Windows 用の予算
（`editor_windows_*` / `editor_eval_windows`）で実行する。コマンドと macOS との差分は
`docs/development.md` の Benchmark Policy「Windows」を参照。合格条件は同じ。

## 公開

リリース実行の明示的な依頼と性能ゲートの合格がそろった場合のみ、
`PERF_GATE` に上記の証跡を設定し、指定された bump で一度だけ実行する。

```bash
./scripts/publish.sh "$BUMP"
```

このコマンドは `version-release.yml` に処理を委ねる。正式タグの push で
`release.yml` が起動し、develop の push で `release-rc.yml` が起動する。
同期 PR の本文は `scripts/release/collect-closing-issues.sh` で収集する。
gwt-spec Issue も release PR の Closing Issues に含める。
Related Issues / Links にある gwt-spec も Closing Issues に昇格する。

実行結果、タグ、正式リリース、同期 PR と auto-merge の状態を確認する。
タグ作成後の失敗時は [RELEASE.md](../../RELEASE.md) に従い、失敗したジョブだけを再実行する。
