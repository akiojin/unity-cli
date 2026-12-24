#!/usr/bin/env node

// --bump patch|minor|major [--dry-run] prepares a release from Cargo.toml.
// --check-tag vX.Y.Z verifies a tagged checkout before publishing.
// An explicit X.Y.Z retains the original three-manifest sync interface.
import { execFileSync, spawnSync } from 'node:child_process'
import { readFileSync, writeFileSync } from 'node:fs'
import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const script = fileURLToPath(import.meta.url)
const packages = ['package.json', 'UnityCliBridge/Packages/unity-cli-bridge/package.json']
const readmes = ['', '.de', '.es', '.fr', '.it', '.ja', '.zh'].map(lang => 'README' + lang + '.md')
const read = (root, file) => readFileSync(resolve(root, file), 'utf8')

function stable(version) {
  if (!/^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(version)) {
    throw new Error('Expected stable X.Y.Z version, got ' + version)
  }
  return version
}

export function nextVersion(current, bump) {
  const [major, minor, patch] = stable(current).split('.').map(BigInt)
  switch (bump) {
    case 'patch':
      return [major, minor, patch + 1n].join('.')
    case 'minor':
      return [major, minor + 1n, 0].join('.')
    case 'major':
      return [major + 1n, 0, 0].join('.')
    default:
      throw new Error('Expected patch, minor or major')
  }
}

function cargoPackage(root) {
  const text = read(root, 'Cargo.toml')
  const lines = text.split('\n')
  let inPackage = false
  for (const [i, line] of lines.entries()) {
    if (/^\s*\[/.test(line)) inPackage = /^\s*\[package\]\s*(?:#.*)?$/.test(line)
    if (!inPackage) continue
    const match = line.match(/^\s*version\s*=\s*"([^"]+)"/)
    if (match) {
      const current = stable(match[1])
      return {
        current,
        replace(next) {
          lines[i] = line.replace(current, next)
          return lines.join('\n')
        }
      }
    }
  }
  throw new Error('Missing [package] version in Cargo.toml')
}

function tagExists(root, tag) {
  const result = spawnSync('git', ['show-ref', '--verify', '--quiet', 'refs/tags/' + tag], {
    cwd: root
  })
  if (result.error) throw result.error
  if (result.status === 1) return false
  if (result.status !== 0) throw new Error('Could not check tag ' + tag)
  return true
}

export function releasePlan(root, bump, exists = tag => tagExists(root, tag)) {
  const { current } = cargoPackage(root)
  const next = nextVersion(current, bump)
  if (exists('v' + next)) throw new Error('Tag v' + next + ' already exists')
  return { current, next }
}

export function replaceReadmePin(text, current, next) {
  const pin = /UNITY_CLI_VERSION=v\d+\.\d+\.\d+(?![\w.+-])/g
  let matched = false
  const updated = text.replace(pin, value => {
    if (value !== 'UNITY_CLI_VERSION=v' + current) return value
    matched = true
    return 'UNITY_CLI_VERSION=v' + next
  })
  if (!matched) throw new Error('Missing installer pin for v' + current)
  return updated
}

export function verifyTag(root, tag) {
  const { current } = cargoPackage(root)
  if (tag !== 'v' + current) throw new Error('Expected tag v' + current + ', got ' + tag)
  for (const file of packages) {
    if (JSON.parse(read(root, file)).version !== current) {
      throw new Error(file + ' does not match ' + tag)
    }
  }
  return current
}

function syncManifests(root, next) {
  const files = packages.map(file => {
    const pkg = JSON.parse(read(root, file))
    pkg.version = next
    return [file, JSON.stringify(pkg, null, 2) + '\n']
  })
  files.push(['Cargo.toml', cargoPackage(root).replace(next)])
  for (const [file, text] of files) writeFileSync(resolve(root, file), text)
}

function prepare(root, { current, next }) {
  const pins = readmes.map(file => [file, replaceReadmePin(read(root, file), current, next)])
  // The previous stable tag may be on main's merge commit, outside develop's ancestry.
  const notes = execFileSync('git-cliff', ['--tag', 'v' + next, 'v' + current + '..HEAD'], {
    cwd: root,
    encoding: 'utf8'
  }).trim()
  if (!notes.startsWith('## [' + next + ']')) throw new Error('Missing release notes for ' + next)
  const changelog = notes + '\n\n' + read(root, 'CHANGELOG.md')
  syncManifests(root, next)
  execFileSync('cargo', ['update', '-w'], { cwd: root, stdio: ['ignore', 'pipe', 'inherit'] })
  for (const [file, text] of pins) writeFileSync(resolve(root, file), text)
  writeFileSync(resolve(root, 'CHANGELOG.md'), changelog)
  verifyTag(root, 'v' + next)
}

function main(root, args) {
  const [mode, value, flag] = args
  if (mode === '--check-tag' && args.length === 2) return verifyTag(root, value)
  if (mode === '--bump' && (args.length === 2 || (args.length === 3 && flag === '--dry-run'))) {
    const plan = releasePlan(root, value)
    if (!flag) prepare(root, plan)
    return plan.next
  }
  if (args.length === 1) {
    const next = stable(mode.replace(/^v/, ''))
    syncManifests(root, next)
    return next
  }
  throw new Error(
    'Usage: update-versions.mjs --bump patch|minor|major [--dry-run] | --check-tag vX.Y.Z | X.Y.Z'
  )
}

if (process.argv[1] && resolve(process.argv[1]) === script) {
  try {
    console.log(main(resolve(dirname(script), '../..'), process.argv.slice(2)))
  } catch (error) {
    console.error(error.message)
    process.exitCode = 1
  }
}
