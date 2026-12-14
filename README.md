# unity-cli

[日本語](README.ja.md) | [中文](README.zh.md) | [Français](README.fr.md) | [Deutsch](README.de.md) | [Italiano](README.it.md) | [Español](README.es.md)

`unity-cli` is a Rust CLI that lets Claude Code control Unity Editor over direct TCP.
It is the successor to [`unity-mcp-server`](https://github.com/akiojin/unity-mcp-server), redesigned from Node.js + MCP to a native binary workflow.

## Why unity-cli

- Operate Unity from Claude Code with focused skills and typed commands.
- Access 144 runtime Unity Tool APIs and 11 Reference Cache tools across scene, asset, code, test, UI, and editor domains.
- Run as a single binary with fast startup and low overhead.

## Features added since v0.13

The [executable tool examples](docs/tools.md#v013v015-executable-examples) cover:

- PlayMode test results across Domain Reload; keyboard/gamepad holds, mouse/touch
  simulation, input sequences and InputAction notification checks.
- MP4, WebM and PNG frame-sequence recording, plus method hot reload previews.
- Timeline asset/track/clip editing, Lighting/NavMesh/NavMeshSurface/Occlusion bake
  jobs, standalone Player builds and signed iOS builds with status polling.

For an [iOS Development Player over USB](#ios-development-player-over-usb), run
`unity-cli devices`, then `unity-cli --target device system ping` from
the project directory. Use `--device <UDID>` to select one phone.

Start with `unity-playmode-testing` for runtime/input/capture/hot reload,
`unity-asset-management` for Timeline, and `unity-editor-tools` for build/bake jobs.
Package and scene prerequisites are listed with each example.

## How It Works

```text
Claude Code
  -> Skills (on demand)
  -> unity-cli
  -> Unity Editor (TCP bridge)
```

The Rust CLI sends scene and asset operations to the Unity Editor Bridge over TCP.
File operations such as `read` and `search` run locally. C# symbol tools such as
`find_symbol` and `find_refs` can use the C# language server without a Unity connection.

## Getting Started

### Editor compatibility

The Bridge requires Unity 2022.3 or newer. The macOS matrix covers
2022.3.62f3, 6000.0.84f1, 6000.3.25f1, 6000.4.11f1, 6000.5.3f1,
6000.6.3f1, 6000.7.0a2 and 6000.7.0b2 (acceptance E2E: PASS on 2026-09-30). See the
[verification dates and results](docs/editor-compatibility.md) before choosing a version.
The tested 6000.7 macOS Editors use Mono; CoreCLR Player builds are outside this matrix.
Windows baseline and all-tools checks passed on 6000.3.28f1, 6000.6.8f1 and
Unity 7.0 Alpha 7000.0.0a16 against the updated source on 2026-11-10.
The latter runs its Editor on CoreCLR; see the linked Windows results for the
exact alpha build, packages and tested scope.

### Install or update with an LLM agent

The shortest way is to ask. Open Claude Code, Codex, or another coding agent in
your Unity project and say:

> Set up akiojin/unity-cli

That one request is enough. The agent reads this section (or, with the plugin
below, the `unity-cli-usage` skill) and runs these steps itself:

1. If `unity-cli` is not on `PATH`, run the Quick Install script without asking
   for a manual step:
   - macOS / Linux: `curl -fsSL https://raw.githubusercontent.com/akiojin/unity-cli/main/scripts/install.sh | sh`
     (use `~/.local/bin/unity-cli` if `~/.local/bin` is not on `PATH`)
   - Windows (PowerShell): `irm https://raw.githubusercontent.com/akiojin/unity-cli/main/scripts/install.ps1 | iex`
     (open a new shell to pick up the updated user `PATH`)
2. Before changing the project, tell the user that setup edits
   `Packages/manifest.json` (adds the OpenUPM scoped registry and
   `com.akiojin.unity-cli-bridge` pinned to the CLI version) and, for
   legacy-input-only projects, sets `activeInputHandler` to Both in
   `ProjectSettings/ProjectSettings.asset`.
3. From the Unity project root, run
   `unity-cli --output json setup --launch-editor`. `ok: true` means the Editor
   answered `ping` for this project. On `ok: false`, follow `editor.hint` (the
   first import can take several minutes; rerun `setup` to keep waiting).
4. Run `unity-cli lsp install`, then `unity-cli lsp doctor`, and confirm
   `binaryExists: true`. The C# editing tools need the LSP.
5. Verify with `unity-cli system ping`. If it fails, run
   `unity-cli doctor --output json` and follow the `diagnosis` code.

For more control (updating an existing install, pinned versions, and keeping the
bridge package on the CLI version), use the full prompt instead.

Copy this prompt into Claude Code, Codex, or another coding agent opened in
your Unity project. Run the same prompt again later to update the CLI and the
Unity bridge package together:

```text
Install or update unity-cli for this Unity project, keep the Unity bridge
package on the same version as the CLI, and connect it to the Unity Editor.

1. Detect my OS (macOS, Linux, or Windows).
2. If `unity-cli` is not already on PATH, run the official Quick Install script:
   - macOS / Linux: curl -fsSL https://raw.githubusercontent.com/akiojin/unity-cli/main/scripts/install.sh | sh
   - Windows (PowerShell): irm https://raw.githubusercontent.com/akiojin/unity-cli/main/scripts/install.ps1 | iex
3. If `unity-cli` is already on PATH, update it to the latest release instead.
   If UNITY_CLI_NO_AUTO_UPDATE=1 or UNITY_CLI_VERSION is set, I pinned the
   version on purpose: do not update it; tell me and ask first. Otherwise
   resolve where the binary really lives (follow symlinks) and update it the
   way it was installed:
   - Quick Install (managed copy under ~/.unity/tools): unity-cli cli install
   - Homebrew: brew upgrade akiojin/tap/unity-cli
   - Anything else (cargo install, manual download): tell me how it was
     installed and ask before changing it.
4. Check that `unity-cli --version` works from PATH. On macOS / Linux, if it is
   not found, add ~/.local/bin to PATH for this shell and tell me the line to add
   to my shell profile. On Windows, open a new shell so the updated user PATH applies.
5. Before changing my project, tell me that setup edits Packages/manifest.json
   (adds the OpenUPM scoped registry and com.akiojin.unity-cli-bridge pinned to
   the CLI version) and, for legacy-input-only projects, sets activeInputHandler
   to Both in ProjectSettings/ProjectSettings.asset. Wait for my confirmation.
6. From the Unity project root, run: unity-cli --output json setup --launch-editor
   If the JSON has ok: false, follow editor.hint (the first import can take
   several minutes; rerun setup to keep waiting).
7. Install the C# LSP, which the C# editing tools need: unity-cli lsp install
   Then run: unity-cli lsp doctor
   Confirm that binaryExists is true.
8. Check the bridge version with: unity-cli --output json bridge status
   - If source is registry and versionCheck.status (here or in the setup
     report) is mismatch: tell me that this changes the
     com.akiojin.unity-cli-bridge line in Packages/manifest.json to the CLI
     version and wait for my confirmation. Then run: unity-cli bridge upgrade
     and let the Unity Editor reimport the package.
   - If source is custom or embedded (Git URL, local path, or a copy under
     Packages/), or versionCheck.status is unknown: do not rewrite it. Report
     the source and both versions to me instead.
9. Verify the connection with: unity-cli system ping
   Confirm that versionCheck.status is match (the CLI and the bridge use the
   same version).
10. If any step fails, run: unity-cli doctor --output json
   Report the diagnosis code and follow its hint before retrying.
```

**Claude Code plugin**: install the `unity-cli` plugin from Claude Code
Marketplace to give the agent the Unity workflow skills:

```bash
/plugin marketplace add akiojin/unity-cli
```

The plugin ships skills; the binary and the Unity bridge are bootstrapped on
demand. When a task needs Unity and `unity-cli` is missing, the
`unity-cli-usage` skill has the agent run the Quick Install script and then
`unity-cli setup` in your Unity project (it tells you before editing
`Packages/manifest.json`).

**Codex Skills**: when using this repository with Codex, skills are available
via `.agents/skills/` (symlinks to the plugin source, also exposed through
`.claude/skills/`). No additional setup is required - just clone the repository.

### Install manually

#### Quick Install (recommended)

macOS (Apple silicon / Intel) and Linux:

```bash
curl -fsSL https://raw.githubusercontent.com/akiojin/unity-cli/main/scripts/install.sh | sh
```

Windows (PowerShell):

```powershell
irm https://raw.githubusercontent.com/akiojin/unity-cli/main/scripts/install.ps1 | iex
```

Both installers download the release binary into the managed layout
`~/.unity/tools/unity-cli/{rid}/` and verify it against the release
`SHA256SUMS` before installing; a checksum mismatch aborts the install and
leaves the existing binary untouched. `install.sh` symlinks it to
`~/.local/bin/unity-cli`; `install.ps1` adds the managed directory to the user
`PATH`. Set `UNITY_CLI_VERSION=v0.22.0` to pin a release. After the initial
install the CLI checks for updates automatically in the background, and every
update is verified against the same checksums.

The installers set up the CLI only. The C# editing tools also need the C# LSP; install it with `unity-cli lsp install` as described under "Project setup" below.

If `~/.local/bin` is not in your PATH, add the following to your shell profile
(e.g. `~/.zshrc` or `~/.bashrc`):

```bash
export PATH="$HOME/.local/bin:$PATH"
```

To disable auto-update, turn off **Auto-update unity-cli** in the Unity Editor under Project Settings > Unity CLI Bridge. The setting is stored in EditorPrefs (key `UnityCli.Cli.AutoUpdate`), so it applies to every project on this computer and is not shared through version control. `UNITY_CLI_NO_AUTO_UPDATE=1` disables auto-update regardless of that setting. `unity-cli cli doctor` shows the effective value and where it comes from (`autoUpdate`).

If an update check fails (for example when the unauthenticated GitHub API limit of 60 requests per hour is used up), the CLI prints a warning to stderr and tries again about 10 minutes later. Set `GITHUB_TOKEN` or `GH_TOKEN` to authenticate the request. When the latest release could not be checked, `unity-cli cli doctor` and `unity-cli lsp doctor` report `updateAvailable: null` with the reason in `latestError`.

The Apple silicon CLI requires macOS 13.4 or newer, matching its bundled ONNX
Runtime. The Intel CLI targets macOS 10.13; reference embeddings also require a
compatible ONNX Runtime installation. To build from source on Apple silicon,
install Xcode Command Line Tools and set `MACOSX_DEPLOYMENT_TARGET=13.4` (or newer).
The build links compiler-rt from the selected Xcode toolchain for CoreML's OS
availability checks.

#### Package Managers

```bash
brew install akiojin/tap/unity-cli     # macOS / Linux (Homebrew)
```

Homebrew installs are updated by `brew upgrade`.
The Windows winget package is not yet published (tracked in #537); use the
PowerShell Quick Install command above until publication is complete.
On Intel macOS, reference embeddings (`unity-cli reference embed-build` / `embed-search`) load ONNX Runtime
dynamically; the Homebrew formula installs `onnxruntime`, otherwise run
`brew install onnxruntime` or set `ORT_DYLIB_PATH`.

#### Releases or cargo install

Install the published crate from crates.io. The release workflow publishes it
with `cargo publish`:

```bash
cargo install unity-cli
```

You can also download the latest binary from [GitHub
Releases](https://github.com/akiojin/unity-cli/releases), or install from a
local checkout:

```bash
git clone https://github.com/akiojin/unity-cli.git
cd unity-cli
cargo install --path .
```

To build the CLI and the C# language server from source, run these commands
from the repository root with Rust and the .NET 10 SDK installed.

```sh
cargo build --release
dotnet build lsp/Server.csproj
```

#### Project setup

One-command project setup (binary check → bridge install → Editor connection):

```bash
cd /path/to/YourUnityProject
unity-cli --output json setup --launch-editor
```

`setup` adds the OpenUPM scoped registry and `com.akiojin.unity-cli-bridge`
(pinned to the CLI version) to `Packages/manifest.json`, optionally launches
the project's Unity Hub Editor, waits for the bridge, and returns one JSON
report. `unity-cli bridge install | upgrade | status` manage the package on
their own; `install` is idempotent, and `setup` / `system ping` report a
`versionCheck` when the CLI and bridge versions differ. When the project still
uses only the legacy Input Manager and the Editor is closed, `install` also sets
`activeInputHandler` to Both in `ProjectSettings/ProjectSettings.asset`, so the
Input System dependency imports without a blocking restart prompt.

Unity-side bridge package, manual alternatives (choose one):

**OpenUPM**:

```bash
openupm add com.akiojin.unity-cli-bridge
```

**Git URL** (Unity Package Manager):

```text
https://github.com/akiojin/unity-cli.git?path=UnityCliBridge/Packages/unity-cli-bridge
```

The C# editing tools (`write_csharp_file`, `create_csharp_file`, `apply_csharp_edits`, `rename_symbol`, `replace_symbol_body`, `insert_before_symbol`, `insert_after_symbol`, `remove_symbol`) need the C# LSP, which is installed separately. Whichever way the CLI was installed, install the LSP once per computer and confirm that `lsp doctor` reports `binaryExists: true`:

```bash
unity-cli lsp install
unity-cli lsp doctor
```

#### Release candidates

Every push to `develop` publishes a prerelease `vX.Y.Z-rc.N` on [GitHub Releases](https://github.com/akiojin/unity-cli/releases). To try one, install that tag:

```bash
# macOS / Linux
curl -fsSL https://raw.githubusercontent.com/akiojin/unity-cli/main/scripts/install.sh | UNITY_CLI_VERSION=vX.Y.Z-rc.N sh
```

```powershell
# Windows (PowerShell)
$env:UNITY_CLI_VERSION = 'vX.Y.Z-rc.N'; irm https://raw.githubusercontent.com/akiojin/unity-cli/main/scripts/install.ps1 | iex
```

A release-candidate CLI reports `X.Y.Z-rc.N` as its version and does not update itself. OpenUPM carries stable versions only, so `setup` and `bridge upgrade` declare the bridge by Git URL at the CLI's own tag instead of the OpenUPM pin (Unity needs Git installed for this):

```text
https://github.com/akiojin/unity-cli.git?path=UnityCliBridge/Packages/unity-cli-bridge#vX.Y.Z-rc.N
```

`bridge status` reports this as `source: git`. The bridge package in that tag has the same `X.Y.Z-rc.N` version, so `versionCheck` still requires an exact match. To return to the stable release, run the installer without `UNITY_CLI_VERSION`, then `unity-cli bridge upgrade`, which pins the OpenUPM version again.

#### Connection check

```bash
unity-cli system ping
unity-cli doctor --output json   # when ping fails: SAFE_MODE / BRIDGE_NOT_INSTALLED / PORT_IN_USE / ...
```

#### Managed binary maintenance

```bash
unity-cli cli doctor
unity-cli cli install
```

`unityd` and `lspd` automatically refresh their managed `unity-cli` / C# LSP binaries on daemon startup.
The managed copies live under `UNITY_CLI_TOOLS_ROOT` (or the OS default tools directory) and are updated without an interactive confirmation prompt.

## Skills (23)

These skills are written as workflow guides, not just command catalogs. They are designed to trigger from natural Unity requests such as "create a test scene", "trace references to this MonoBehaviour", or "run PlayMode tests and capture a screenshot". The list matches [docs/skills.md](docs/skills.md) and the plugin directories under `.claude-plugin/plugins/unity-cli/skills/`.

| Category | Skills |
| --- | --- |
| Getting Started | `unity-project-bootstrap`, `unity-cli-usage` |
| Scenes & Objects | `unity-scene-create`, `unity-scene-inspect`, `unity-gameobject-edit`, `unity-prefab-workflow` |
| Assets | `unity-2d-sprite-tilemap`, `unity-asset-management`, `unity-audio-setup`, `unity-addressables` |
| Code | `unity-csharp-navigate`, `unity-csharp-edit`, `unity-csharp-reference` |
| Runtime & Testing | `unity-playmode-testing`, `unity-input-system`, `unity-ui-toolkit-build`, `unity-localization`, `unity-ui-automation`, `unity-development-loop`, `unity-vfx-graph` |
| Editor | `unity-editor-tools`, `unity-package-management`, `unity-urp-setup` |

`gh-skills-sync` lives in `dev-skills/` and is a development-only helper. It is not part of the plugin.

## Quick Examples

Import local `.unitypackage` files or downloaded Asset Store packages without a
dialog, waiting for compilation and domain reload:

```bash
unity-cli package import /absolute/path/Small.unitypackage --output json
unity-cli package cache-list --output json
unity-cli package cache-import "Small Package" --output json
# Open My Assets, press Download manually, then import automatically:
unity-cli package asset-store-import 12345 --download-timeout-ms 600000 --output json
```

Use `--cache-path` or `UNITY_CLI_ASSET_STORE_CACHE_PATH` for a custom cache.
See [package import commands](docs/tools.md#unitypackage-and-asset-store-cache)
for selection IDs, timeouts and recovery. `package asset-store-open [name-or-id]`
and `package asset-store-wait <name-or-id>` run the display and wait stages
separately. Download, login and ownership checks remain manual in Unity; the CLI
never presses Download or reads Unity account tokens.

```bash
# Connectivity
unity-cli system ping

# Create a scene
unity-cli scene create MainScene

# Create a GameObject through raw tool call
unity-cli raw create_gameobject --json '{"name":"Player"}'

# Search C# code (local tool)
unity-cli tool call search --json '{"pattern":"PlayerController"}'

# Inspect machine-readable tool schema
unity-cli tool schema create_scene --output json

# Dry-run mutating tool calls (no side effects)
unity-cli --dry-run tool call create_scene --json '{"sceneName":"PreviewScene"}'

# Run EditMode tests
unity-cli tool call run_tests --json '{"mode":"editmode"}'
```

## Local Development Player

Add `UNITY_CLI_RUNTIME` to the target's Scripting Define Symbols, enable
Development Build and launch the built Player. Run these commands from the Unity project directory.

```sh
unity-cli --target player system ping
unity-cli --target player tool list
unity-cli --target player raw get_hierarchy --json '{}'
```

Check that the reply identifies a Player. The default target is the Editor.
Use `--project-path` to select a project. If several Players from that project
are running, close the extra instances or specify the listening port.
Keep development builds private. For distribution, disable Development Build.

## iOS Development Player over USB

Run `unity-cli --target device doctor` to check the host USB transport.

### Build and install

1. On a Mac, install Xcode, iOS Build Support for the selected Unity Editor,
   and the matching CLI and Bridge with device support. Sign in to Xcode with
   an account able to provision the device. Connect the iPhone over USB,
   unlock it, trust the Mac and enable Developer Mode. Keep the cable attached.
2. Open the project, switch to the iOS device target and save the scene.
   Set the Bundle Identifier and Apple Developer Team ID in Player Settings.
   Enable the built-in Screen Capture module if the template omits it.
   Add `UNITY_CLI_RUNTIME` to the iOS Scripting Define Symbols. Wait for compilation.
3. In the project directory, replace the sample scene and use an absolute
   output path in a new directory. Run the following commands, substituting
   the returned ID. Repeat the status query until the state is `succeeded`.

```sh
unity-cli devices
unity-cli raw build_player --json '{"target":"iOS","development":true,"scenes":["Assets/Scenes/SampleScene.unity"],"outputPath":"/Users/me/Builds/ios-001/Game.app"}'
unity-cli raw get_build_status --json '{"buildId":"BUILD_ID"}'
```

Unity exports to the adjacent Xcode directory. The Editor invokes xcodebuild
with automatic provisioning updates, checks the provisioning profile and
verifies the signature. If signing fails, check the account, team, bundle ID,
device registration and Xcode project. Use a fresh output directory to retry.

Use the USB serial from `devices` and the app's Bundle Identifier.
Install and launch separately, then keep the app in the foreground.

```sh
PHONE='DEVICE_UDID'
xcrun devicectl device install app --device "$PHONE" /Users/me/Builds/ios-001/Game.app
xcrun devicectl device process launch --device "$PHONE" com.example.game
unity-cli --target device --device "$PHONE" system ping
unity-cli --device "$PHONE" tool list
unity-cli --device "$PHONE" raw get_hierarchy --json '{}'
```

Expect a Player pong, the Player tool list and a hierarchy from the running
scene. If the signing profile expires, renew provisioning in Xcode, rebuild
and reinstall. A free provisioning profile can expire after seven days.

### Selection and security

With one USB phone, `--target device` is sufficient. `--device` or
`UNITY_CLI_DEVICE` selects a serial and implies the device target. Leave host
and port overrides unset for automatic USB routing. A CoreDevice network
tunnel alone does not establish USB reachability. Each invocation uses a
short-lived local relay and probes the Player starting at port 6400 through 6420.

The Editor publishes a private build record only after signing a bridge-enabled
development build. Records under `~/.unity-cli/builds` are keyed by Bundle
Identifier and project path. Use `--project-path` or `UNITY_PROJECT_ROOT` for an
exact match. Otherwise the deepest containing project wins, followed by a
single unambiguous record. On `AMBIGUOUS_BUILD`, check paths and timestamps.
The CLI never tries other records after an authentication failure.

The token can be extracted from the app and its build files. Keep these files
and development builds private. Build without Development or without the define
for distribution. Rebuilding a bridge-enabled app replaces its local credential.
Reinstall the matching app. Re-signing alone preserves the embedded token.
Protect old copies since a running old app can still accept its old token.

Observations in `~/.unity-cli/devices` contain no credential.
`unity-cli devices forget "$PHONE"` removes only the cached observation.
Override these two directories with `UNITY_CLI_BUILDS_DIR` (Editor and CLI)
and `UNITY_CLI_DEVICES_DIR` (CLI). Do not share build records in bug reports.

### Repeatable checks for contributors

From a checkout of this repository with a running iOS Editor, use a dedicated project and test phone. The E2E
script installs the signed build and relaunches the app, replacing an existing
installation with the same identifier. It skips if no matching USB phone exists.

```sh
python3 scripts/e2e-ios-device.py --project-path /Users/me/Game --device "$PHONE" --scene Assets/Scenes/SampleScene.unity --output /Users/me/Builds/ios-002/Game.app
cargo test --bin unity-cli device_through_standalone
```

For rotation, run the script again with a new output directory and
`--check-rotation` while the previous Player is running. The Unix Cargo test
uses simulated USB and a local TCP server. Set `UNITY_CLI_TEST_PLAYER_LOCK`
to a running local Standalone Player lockfile to use its real listener.

### Interpreting a connection attempt

| Observation | State | Action |
| --- | --- | --- |
| Authenticated Player pong | `ready` | Use the Player tools. |
| All candidate ports refuse the connection | `not-running` | Install or launch the app. USB cannot distinguish these cases. |
| Connection or ping times out | `unresponsive` | Unlock and foreground the app. Suspension is possible. |
| USB device absent or transport unavailable | `unreachable` | Check the cable and usbmuxd service. |
| Explicitly unpaired | `unreachable` | Unlock and trust this computer. |
| Authentication rejected | `unreachable` | Check the selected project and install its matching build. |

On macOS the CLI reads pairing status from `xcrun devicectl list devices` when available. Missing or unmatched information gives `unknown`. An authenticated ping still checks reachability. A past observation cannot establish that an app has exited.

## GWT Spec Workflow

The [specification index](specs/README.md) lists the areas managed in `specs/`.
Propose changes to these specifications in a pull request. Use Issues for
discussion, change requests, bugs, tasks and verification results.
Areas awaiting migration continue to use their existing `gwt-spec` Issues.

## Contributing

External contributions should target the `develop` branch. Read
[CONTRIBUTING.md](CONTRIBUTING.md) before opening a PR, especially for branch
policy, required CI, and skill documentation changes.

## Configuration

| Variable | Description | Default |
| --- | --- | --- |
| `UNITY_PROJECT_ROOT` | Directory containing `Assets/` and `Packages/` | auto-detect |
| `UNITY_CLI_HOST` | Unity Editor host | `127.0.0.1` |
| `UNITY_CLI_PORT` | Unity Editor port | `6400` |
| `UNITY_CLI_AUTH_TOKEN_FILE` | Editor lockfile JSON containing `authToken` for remote or mounted credentials | *(unset)* |
| `UNITY_CLI_ALLOW_UNAUTHENTICATED` | Temporary migration opt-out. Only `1` enables it | *(unset)* |
| `UNITY_CLI_TIMEOUT_MS` | Command timeout (ms) | `30000` |
| `UNITY_CLI_LSP_MODE` | LSP mode (`off` / `auto` / `required`). `auto` prefers the C# LSP for symbol search and falls back to the local index (`backend: "index"`, `fallbackReason`). With `off`, `create_class` writes files directly; other C# write tools still require the LSP. | `auto` |
| `UNITY_CLI_LSP_AUTO_TIMEOUT_MS` | Upper bound (ms) for an `auto` symbol search to wait for the LSP before falling back to the local index | `10000` |
| `UNITY_CLI_LSPD_START_TIMEOUT_MS` | Time to wait for a live lspd to answer its startup ping (ms) | `60000` |
| `UNITY_CLI_TOOLS_ROOT` | Downloaded tools root directory | OS default |
| `UNITY_CLI_UNITYD_PORT` | Windows unityd loopback TCP port (client and daemon) | `6422` |
| `UNITY_CLI_LSPD_PORT` | Windows LSP daemon loopback TCP port (client and daemon) | `6421` |
| `UNITY_CLI_NO_AUTO_UPDATE` | Disable background auto-update (`1` to disable); overrides the EditorPrefs setting | *(unset)* |

### Editor authentication

The CLI reads the matching Editor's token from `~/.unity-cli/editors/<pid>.json`
and sends it on each request. Keep this file private. After a domain reload,
reconnect to pick up the new token. For a remote Editor, point
`UNITY_CLI_AUTH_TOKEN_FILE` at a protected copy of the current lockfile.
TCP traffic is unencrypted. Keep the default loopback binding or use a trusted
network or encrypted tunnel. The temporary migration setting accepts missing
tokens only when set to `1` on the Editor. Incorrect tokens are always rejected.

### C# language server

In `auto` mode, `get_symbols`, `find_symbol`, `find_refs` and `build_index`
prefer the LSP. If it is missing, the CLI starts installation in the background.
If the server is missing, fails to start or times out, inspect `backend: "index"`,
`fallbackReason` and `fallbackDetail` in the result. Choose `required` to get
an error instead, or `off` to use the local index for those operations.

Leave `UNITY_CLI_LSP_MODE` unset for a direct LSP session on writes such as
`write_csharp_file`. Explicit `auto` or `required` routes these writes through
`lspd`. If the daemon exits during startup, check the reported `lspd.log` path.
The startup timeout applies only while the process is alive.

### Environment and daemon ports

Legacy MCP-prefixed variables are not supported. Use `UNITY_CLI_*` only.
Windows daemon ports accept integers from 1 to 65535; unset them to restore the
defaults. Pass the same values to the daemon and its CLI clients.
Authentication, Docker, and WSL2 are covered in the [configuration guide](docs/configuration.md).

## Documentation

- Full command and tool catalog: [docs/tools.md](docs/tools.md)
- Skill contract and inventory: [docs/skills.md](docs/skills.md)
- Configuration guide: [docs/configuration.md](docs/configuration.md)
- Architecture: [specs/core/architecture.md](specs/core/architecture.md)
- Development principles: [specs/core/constitution.md](specs/core/constitution.md)
- Hot reload: [docs/hot-reload.md](docs/hot-reload.md)
- Migration notes: [docs/migration-notes.md](docs/migration-notes.md)
- MCP thin adapter and client configuration: [docs/mcp.md](docs/mcp.md)
- Comparison with the official Unity CLI (features, latency benchmark, using both together): [docs/comparison.md](docs/comparison.md)
- Development workflow and CI: [docs/development.md](docs/development.md)
- Asset Store download feasibility and constraints: [research](docs/asset-store-download-research.md)
- Contribution guide: [CONTRIBUTING.md](CONTRIBUTING.md)
- Release process: [RELEASE.md](RELEASE.md)
- Attribution templates: [ATTRIBUTION.md](ATTRIBUTION.md)

## License

Keep the copyright and permission notices in the [MIT license](LICENSE) when redistributing.
We recommend crediting unity-cli in your application's README, credits or About
screen. See [ATTRIBUTION.md](ATTRIBUTION.md) for templates.
