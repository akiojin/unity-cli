import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import test from 'node:test'
import {
  nextVersion,
  replaceReadmePin,
  releasePlan,
  verifyTag
} from '../../scripts/release/update-versions.mjs'

test('bump resets lower components and rejects malformed releases', () => {
  assert.equal(nextVersion('0.22.9', 'patch'), '0.22.10')
  assert.equal(nextVersion('1.9.5', 'minor'), '1.10.0')
  assert.equal(nextVersion('2.1.1', 'major'), '3.0.0')
  for (const invalid of ['0.1', '0.1.2-rc.3', '01.2.3', '1.2.3+meta']) {
    assert.throws(() => nextVersion(invalid, 'patch'))
  }
  assert.throws(() => nextVersion('0.1.2', 'other'))
})

test('only current installer pins change, including in translated READMEs', () => {
  const pin = 'UNITY_CLI_VERSION=v0.22.0'
  const history = '0.22.0 CLI / 6000.3.25f1 / UNITY_CLI_VERSION=v0.22.0-rc.1'
  const text = `設定 ${pin}\r\n${history}\r\n${pin}`
  assert.equal(
    replaceReadmePin(text, '0.22.0', '0.23.0'),
    `設定 UNITY_CLI_VERSION=v0.23.0\r\n${history}\r\nUNITY_CLI_VERSION=v0.23.0`
  )
  assert.throws(() => replaceReadmePin(history, '0.22.0', '0.23.0'))
})

const repoRoot = path.resolve(import.meta.dirname, '..', '..')
const scriptPath = path.join(repoRoot, 'scripts', 'release', 'update-versions.mjs')

function makeFixture() {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'unity-cli-update-versions-'))
  fs.mkdirSync(path.join(root, 'scripts', 'release'), { recursive: true })
  fs.mkdirSync(path.join(root, 'UnityCliBridge', 'Packages', 'unity-cli-bridge'), {
    recursive: true
  })
  fs.copyFileSync(scriptPath, path.join(root, 'scripts', 'release', 'update-versions.mjs'))
  fs.writeFileSync(
    path.join(root, 'package.json'),
    `${JSON.stringify({ name: 'unity-cli-workspace', version: '0.1.0' }, null, 2)}\n`
  )
  fs.writeFileSync(
    path.join(root, 'UnityCliBridge', 'Packages', 'unity-cli-bridge', 'package.json'),
    `${JSON.stringify({ name: 'com.akiojin.unity-cli-bridge', version: '0.1.0' }, null, 2)}\n`
  )
  fs.writeFileSync(
    path.join(root, 'Cargo.toml'),
    `[package]
name = "unity-cli"
version = "0.1.0"
edition = "2021"

[dependencies]
serde = "1.0"
`
  )
  return root
}

test('plan uses Cargo package version and rejects an existing stable tag before writing', t => {
  const root = makeFixture()
  t.after(() => fs.rmSync(root, { recursive: true, force: true }))
  const cargo = path.join(root, 'Cargo.toml')
  fs.appendFileSync(cargo, '\n[dependencies.other]\nversion = "9.0.0"\n')
  const original = fs.readFileSync(cargo, 'utf8')
  assert.equal(releasePlan(root, 'minor', () => false).next, '0.2.0')
  assert.throws(() => releasePlan(root, 'minor', tag => tag === 'v0.2.0'), /v0.2.0/)
  assert.equal(fs.readFileSync(cargo, 'utf8'), original)
})

test('reject mismatched stable tag, RC and OpenUPM package drift', t => {
  const root = makeFixture()
  t.after(() => fs.rmSync(root, { recursive: true, force: true }))
  verifyTag(root, 'v0.1.0')
  assert.throws(() => verifyTag(root, 'v0.1.1'))
  assert.throws(() => verifyTag(root, 'v0.1.0-rc.1'))
  fs.writeFileSync(
    path.join(root, 'UnityCliBridge/Packages/unity-cli-bridge/package.json'),
    '{"version":"0.0.9"}'
  )
  assert.throws(() => verifyTag(root, 'v0.1.0'), /unity-cli-bridge/)
})

test('dry run reads git refs without editing the checkout and fails closed outside git', t => {
  const root = makeFixture()
  t.after(() => fs.rmSync(root, { recursive: true, force: true }))
  const run = () =>
    execFileSync(
      process.execPath,
      ['scripts/release/update-versions.mjs', '--bump', 'patch', '--dry-run'],
      {
        cwd: root,
        encoding: 'utf8',
        stdio: 'pipe'
      }
    )
  assert.throws(run, /Could not check tag/)
  execFileSync('git', ['init', '--quiet'], { cwd: root })
  assert.equal(run().trim(), '0.1.1')
  verifyTag(root, 'v0.1.0')
  assert.equal(fs.existsSync(path.join(root, 'CHANGELOG.md')), false)
})

test('update-versions syncs workspace package, Unity package, and Cargo package versions', t => {
  const root = makeFixture()
  t.after(() => fs.rmSync(root, { recursive: true, force: true }))

  execFileSync('node', ['scripts/release/update-versions.mjs', 'v1.2.3'], {
    cwd: root,
    stdio: 'pipe'
  })

  const workspacePackage = JSON.parse(fs.readFileSync(path.join(root, 'package.json'), 'utf8'))
  const unityPackage = JSON.parse(
    fs.readFileSync(
      path.join(root, 'UnityCliBridge', 'Packages', 'unity-cli-bridge', 'package.json'),
      'utf8'
    )
  )
  const cargoToml = fs.readFileSync(path.join(root, 'Cargo.toml'), 'utf8')

  assert.equal(workspacePackage.version, '1.2.3')
  assert.equal(unityPackage.version, '1.2.3')
  assert.match(cargoToml, /\[package\]\nname = "unity-cli"\nversion = "1\.2\.3"/)
  assert.match(cargoToml, /serde = "1\.0"/)
})
