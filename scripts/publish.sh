#!/usr/bin/env bash
set -euo pipefail

# Compatibility entrypoint. Only the tag workflow publishes the crate.
cd "$(dirname "$0")/.."
bump=${1:-}
if [[ ! "$bump" =~ ^(patch|minor|major)$ || $# -gt 2 ]]; then
  echo "Usage: PERF_GATE='<performance evidence>' scripts/publish.sh patch|minor|major [--no-push]" >&2
  exit 2
fi

if [[ "${2:-}" == --no-push || "${PUBLISH_PUSH:-}" == none ]]; then
  exec node scripts/release/update-versions.mjs --bump "$bump" --dry-run
fi
if [[ $# -ne 1 || "${PUBLISH_PUSH:-all}" != all || ! "${PERF_GATE:-}" =~ [^[:space:]] ]]; then
  echo "Supply PERF_GATE and a bump only. For a local preview use --no-push." >&2
  exit 2
fi

exec gh workflow run version-release.yml --ref develop -f "bump=$bump" -f "perf_gate=$PERF_GATE"
