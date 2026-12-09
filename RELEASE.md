# unity-cli Release Guide

## Quick Start

Before preparing a release, require a fresh PASS of the real Editor performance
matrix on macOS (6000.3.25f1 and 2022.3.62f3, frontmost and background), including
the accompanying frontmost eval gate. Follow the commands and evidence checklist
in [Benchmark Policy](docs/development.md#benchmark-policy). Do not substitute
unit tests or a PASS from before the last product/benchmark change.

Then run the publish script from the repository root:

```bash
./scripts/publish.sh patch
```

`scripts/publish.sh` is the release entrypoint. It:

1. Verifies the working tree is clean
2. Bumps the workspace version with `npm version <major|minor|patch>`
3. Syncs the Cargo crate, Unity package, and LSP versions
4. Runs `cargo test`, `dotnet test lsp/Server.Tests.csproj` on .NET 10, and `cargo publish --dry-run`
5. Commits the version sync, creates `vX.Y.Z`, and runs `cargo publish`
6. Pushes the release commit and tag

After the push, GitHub Actions `release.yml` builds the release binaries, generates managed-binary manifests, and uploads the GitHub Release assets.

## Tag Convention

All release tags use the format `vX.Y.Z` (for example `v0.2.3`).

Release candidates use `vX.Y.Z-rc.N` and are created only by `release-rc.yml`
(see below). They are prereleases, not releases: changelog tooling and the
previous-tag lookup in `/release` skip them.

## Release Workflow Details

### `scripts/publish.sh`

Usage:

```bash
./scripts/publish.sh <major|minor|patch> [--tags-only|--no-push] [--remote <name>]
```

Checks performed before publish:

| Step | Description                                                   |
| ---- | ------------------------------------------------------------- |
| 1    | Git working tree is clean (no uncommitted or untracked files) |
| 2    | `node` is available for the version bump                      |
| 3    | `cargo test` passes                                           |
| 4    | `dotnet test lsp/Server.Tests.csproj` passes                  |
| 5    | `cargo publish --dry-run` succeeds                            |
| 6    | `cargo publish` succeeds                                      |

The script then creates the annotated tag `vX.Y.Z` and pushes the commit and tag to the selected remote.

### `.github/workflows/release.yml`

Triggered by:

- Pushes to `main` whose commit message contains `chore(release):`
- Manual dispatch from the GitHub Actions UI

Jobs:

| Job                            | Description                                                                                                   |
| ------------------------------ | ------------------------------------------------------------------------------------------------------------- |
| `create-tag`                   | Creates the release tag if it does not exist yet                                                              |
| `build`                        | Matrix build for `unity-cli` release binaries                                                                 |
| `build-lsp`                    | Matrix build for the bundled C# LSP binaries                                                                  |
| `upload-release` manifest step | Generates `unity-cli-manifest.json` and `csharp-lsp-manifest.json` with RID-specific URLs and SHA-256 digests |
| `upload-release`               | Uploads all built artifacts to the GitHub Release                                                             |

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

## Step-by-Step Release Checklist

1. Ensure the release changes are merged and the working tree is clean
2. Run the [performance matrix](docs/development.md#benchmark-policy) and require
   both versions and both focus conditions to PASS with the 20% regression threshold. Record commands, versions,
   pass/fail counts and log summaries in the release PR.
3. Run:

   ```bash
   ./scripts/publish.sh patch
   ```

4. Verify the [Release workflow](../../actions/workflows/release.yml) succeeds
5. Verify the crate appears on crates.io
6. Verify the [GitHub Release](../../releases) page contains the expected assets

## Troubleshooting

### `publish.sh` fails with "working tree is not clean"

Commit or remove the pending changes, then rerun:

```bash
git status --short
./scripts/publish.sh patch
```

### `publish.sh` fails with `dotnet test`

Install the required .NET SDK and rerun:

```bash
dotnet --info
./scripts/publish.sh patch
```

### `cargo publish` fails with authentication error

Log in to crates.io on the release machine:

```bash
cargo login
./scripts/publish.sh patch
```

### GitHub Actions release workflow fails

- Check the [Actions tab](../../actions/workflows/release.yml) for logs
- Re-run the failed workflow from GitHub Actions after fixing the issue
- If assets are missing, verify the release tag exists on the remote

### Tag already exists

If the release tag was created locally but not pushed successfully:

```bash
git tag -d vX.Y.Z
./scripts/publish.sh patch
```

If the crate was already published to crates.io, you must bump the version before retrying.
