# unity-cli Release Guide

## Quick Start

Before preparing a release, require a fresh PASS of the real Editor performance
matrix on macOS (6000.3.25f1 and 2022.3.62f3, frontmost and background), including
the accompanying frontmost eval gate. Follow the commands and evidence checklist
in [Benchmark Policy](docs/development.md#benchmark-policy). Do not substitute
unit tests or a PASS from before the last product/benchmark change.

Run **Actions → Version Release → Run workflow** once. Select `develop`,
choose `patch`, `minor` or `major`, and fill in `perf_gate` with the PASS
evidence, including the command, Unity versions, counts and log summary.
The workflow copies the attestation to the sync PR. It does not run the Editor matrix.

For the same dispatch from an authenticated shell, export the evidence as
`PERF_GATE` and run `./scripts/publish.sh patch`. Use only one entrypoint.
To preview the next version locally without writing files, creating a tag or dispatching a run,
fetch the tags in an up-to-date checkout and run:

```bash
node scripts/release/update-versions.mjs --bump patch --dry-run
```

## Workflow setup

- Before the first dispatch, land the workflow on the default branch (`main`)
  through a `develop` to `main` PR. This sync does not publish a release.
- The repository secret `PERSONAL_ACCESS_TOKEN` must allow direct pushes to
  protected `develop`, tag creation, PR management and auto-merge. Its pushes
  trigger both downstream workflows. Keep repository auto-merge enabled.
- Configure `CARGO_REGISTRY_TOKEN` for crates.io. Homebrew and winget use
  `HOMEBREW_TAP_TOKEN` and `WINGET_TOKEN` respectively when available.

## Release Workflow Details

### `.github/workflows/version-release.yml`

The workflow reads the current version from `Cargo.toml` on `develop` and
rejects a duplicate stable tag. It includes the history of `main` in the release
commit only if that leaves the tested source unchanged. If a merge would change
files, reconcile the branches and repeat the performance gate before retrying.

The release script updates Cargo and its lockfile, both package manifests and
the installer pins in all seven READMEs. It prepends git-cliff notes since the
previous stable version to `CHANGELOG.md`. An atomic push sends the
`chore(release): vX.Y.Z` commit to `develop` and its annotated tag together.
The last job creates or updates the `develop` to `main` PR and enables auto-merge.

### `.github/workflows/release.yml`

Pushing a stable `vX.Y.Z` tag starts publication. The workflow verifies the
tag against Cargo and both package manifests, including the OpenUPM bridge,
and runs skill lint with the locked dependencies. It publishes to crates.io,
builds the CLI and LSP binaries, uploads manifests and SHA256SUMS to GitHub
Releases, and updates the configured package channels. RC tags are excluded.

Release artifacts include:

- `unity-cli-linux-x64`
- `unity-cli-linux-arm64`
- `unity-cli-osx-arm64`
- `unity-cli-win-x64`
- `unity-cli-manifest.json`
- `csharp-lsp-linux-x64`
- `csharp-lsp-linux-arm64`
- `csharp-lsp-osx-arm64`
- `csharp-lsp-win-x64`
- `csharp-lsp-manifest.json`

### `.github/workflows/release-rc.yml`

Triggered by every push to `develop` (and by manual dispatch from `develop`).
It publishes a GitHub **prerelease** so a build of `develop` can be tried
before the stable release.

- Tag: `vX.Y.Z-rc.N`. `X.Y.Z` is the current `Cargo.toml` version; `N` is one
  more than the highest existing `vX.Y.Z-rc.*` tag
  (`scripts/release/next-rc-tag.sh`), starting at 1.
- Assets: the same binaries, managed-binary manifests and `SHA256SUMS` as a
  stable release. The CLI binaries report `X.Y.Z-rc.N`: the build job sets
  `UNITY_CLI_BUILD_VERSION`, which `src/core/bridge.rs` compiles in.
- The tag points at a commit made only for the tag
  (`scripts/release/create-rc-tag.sh`): the built `develop` commit plus the
  bridge `package.json` version set to `X.Y.Z-rc.N`. The version files on
  `develop` are not changed, and the tag commit is not on `develop`.
- The tag and the prerelease are created at the end, after every build
  succeeded, so a failed run leaves nothing behind and does not use up a number.
- Not published to crates.io, Homebrew or winget. A prerelease is never
  `releases/latest`, so `install.sh`, `install.ps1` and self-update keep using
  the latest stable release.
- `Cargo.toml` on `develop` keeps the last released version until the next
  bump, so candidates built after `vX.Y.Z` shipped are still named
  `vX.Y.Z-rc.N`.

#### Installing a release candidate

OpenUPM carries stable bridge versions only, and the CLI requires the bridge to
have exactly its own version. A release-candidate CLI therefore installs the
bridge from its own tag:

1. Install the CLI from the prerelease:
   `curl -fsSL https://raw.githubusercontent.com/akiojin/unity-cli/main/scripts/install.sh | UNITY_CLI_VERSION=vX.Y.Z-rc.N sh`
   (PowerShell: set `$env:UNITY_CLI_VERSION = 'vX.Y.Z-rc.N'` before
   `install.ps1`). `unity-cli --version` prints `X.Y.Z-rc.N`.
2. Run `unity-cli --output json setup --launch-editor` in the Unity project, or
   `unity-cli bridge upgrade` when the bridge is already declared. Both write
   `https://github.com/akiojin/unity-cli.git?path=UnityCliBridge/Packages/unity-cli-bridge#vX.Y.Z-rc.N`
   to `Packages/manifest.json` instead of the OpenUPM pin; `bridge status`
   reports `source: git`.
3. `unity-cli system ping` reports `versionCheck.status: match`, because the
   bridge package in the tag is `X.Y.Z-rc.N` as well.

A release-candidate CLI does not auto-update (self-update and daemon startup
keep it). To return to the stable release, run the installer without
`UNITY_CLI_VERSION` (or `unity-cli cli install`), then
`unity-cli bridge upgrade`, which pins the OpenUPM version again. Candidates
published before this flow existed (up to `v0.21.1-rc.5`) report the stable
version and have the stable bridge version in their tag.

## Verification and recovery

1. Check that the release commit and tag point to the same revision and that
   both Release and Release Candidate started.
2. Verify the [Release workflow](../../actions/workflows/release.yml), the
   [GitHub Release](../../releases) assets and the version on crates.io.
3. Check the sync PR and its auto-merge status. Merging it does not publish again.

After the atomic push, retry only failed jobs. For a failed sync retry
`sync-main` in Version Release. For failed builds or publication retry the
failed jobs in Release after resolving their cause. Check crates.io before
retrying a publish. A new Version Release run increments the version again.
Never move an existing release tag.
