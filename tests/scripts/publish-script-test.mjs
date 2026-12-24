import assert from 'node:assert/strict'
import fs from 'node:fs'
import path from 'node:path'
import test from 'node:test'

const repoRoot = path.resolve(import.meta.dirname, '..', '..')

test('the legacy entrypoint delegates to Version Release without publishing locally', () => {
  const script = fs.readFileSync(path.join(repoRoot, 'scripts', 'publish.sh'), 'utf8')
  assert.match(script, /gh workflow run version-release\.yml --ref develop/)
  assert.match(script, /-f "bump=\$bump" -f "perf_gate=\$PERF_GATE"/)
  assert.doesNotMatch(script, /npm version|cargo publish|git (tag|push)/)
})
