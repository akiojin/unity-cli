# unity-cli

[日本語](README.ja.md) | [中文](README.zh.md) | [Français](README.fr.md) | [Deutsch](README.de.md) | [Italiano](README.it.md) | [Español](README.es.md)

`unity-cli` is a Rust CLI that lets Claude Code control Unity Editor over direct TCP.
It is the successor to [`unity-mcp-server`](https://github.com/akiojin/unity-mcp-server), redesigned from Node.js + MCP to a native binary workflow.

## Why unity-cli

- Operate Unity from Claude Code with focused skills and typed commands.
- Access 145 runtime Unity Tool APIs and 11 Reference Cache tools across scene, asset, code, test, UI, and editor domains.
- Run as a single binary with fast startup and low overhead.

## How unity-cli compares

Skills and prompt packs hand an AI knowledge and procedures. unity-cli is the
executable tool surface the AI drives — and it bundles its own skills on top.

| | AI skills / prompt packs | unity-cli |
| --- | --- | --- |
| Form | Knowledge and procedures for the AI | A native CLI the AI executes |
| Editor control | Needs a separate tool to act | 145 typed tools built in |
| Verification | Judge from what the AI reports | Builds, tests, frame traces and device runs with measured results |
| Built games and devices | Out of scope | Players and iOS/Android devices over USB |
| Skills | The product itself | 23 skills bundled, on top of the tools |

## Features added since v0.13

The [executable tool examples](README.md#v013v015-executable-examples) cover:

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
See [package import commands](README.md#unitypackage-and-asset-store-cache)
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

On Unity 7, use `build_player` with `development: true`. For a custom build
script, add `UNITY_CLI_DEVELOPMENT_PLAYER` to `BuildPlayerOptions.extraScriptingDefines`
only when Development Build is enabled and the target defines `UNITY_CLI_RUNTIME`.
Never save the per-build symbol in Player Settings.

```sh
unity-cli --target player system ping
unity-cli --target player tool list
unity-cli --target player raw get_hierarchy --json '{}'
```

Check that the reply identifies a Player. The default target is the Editor.
Use `--project-path` to select a project. If several Players from that project
are running, close the extra instances or specify the listening port.
Keep development builds private. For distribution, disable Development Build.

### Frame traces

Use a CLI and Bridge that both include the three frame trace tools. CLI
0.22.0 rejects the expanded Player catalog. For Play Mode, define
`UNITY_CLI_RUNTIME` for the active platform and select the runtime host with
`--target player`. Use the runtime host port if the Editor also listens.

```sh
unity-cli --target player raw start_frame_trace --json '{"mode":"Replay","capacity":36000,"budgetMs":16.667}'
# Run the scenario before stopping.
unity-cli --target player raw stop_frame_trace --json '{}'
unity-cli --target player raw get_frame_trace --json '{"offset":0,"limit":256}'
```

Choose the actual mode from `Step`, `Replay`, `Realtime Agent` and `Batch`.
Starting a new trace replaces the previous stopped trace. Capacity is
1–100000 frames. Fetch pages of 1–1000 rows using `nextOffset` until null.
Optional `fromFrame` and `toFrame` are inclusive. Statistics cover the whole
selected range, including elapsed intervals ending in it. Frame times and
bridge costs use milliseconds. Unity's `deltaTime` uses seconds.
`recording` describes the measurement condition and `active` the current
recorder state. Check `overwritten`, `missing`, `droppedInputMarkers` and
`metricErrors` for run-wide loss. A frame without a consecutive predecessor
has no duration. A missing input stage has no latency.

In game code guarded by
`UNITY_CLI_RUNTIME && (UNITY_EDITOR || DEVELOPMENT_BUILD || UNITY_CLI_DEVELOPMENT_PLAYER)`,
use `UnityCliBridge.RuntimeBridge.FrameTrace` on the main thread.
Register up to 16 allocation-free readers before starting, for example
`FrameTrace.Register("hp", () => health)`. Pass null to unregister for
subsequent runs. Call `GameTick(tick)` as the game advances. Use one unique
numeric ID per input change in `Injected(id)`, `Applied(id)`, `Consumed(id)`
and `Reacted(id)` at the corresponding observation points. Report application
when the device state actually changes. Call the latter two from game logic.
Each page returns all retained stages for IDs touching that page, so join
pages by ID. Physical touch-to-display latency requires external measurement.

To measure the same Development binary without starting the runtime host,
set `UnityCliBridge.RuntimeBridge.UnityCliRuntime.DisableStartup = true`
before the first scene loads. Compare with a separate build that omits
`UNITY_CLI_RUNTIME` to assess the cost of including the bridge.

### On-device agents

Use `AgentRun<T>` from a Player custom tool to run a local policy on each
Unity update.

#### BulletHell verification app

Use a disposable copy of the verification app with the BulletHell demo
(`Assets/Demos/BulletHell/BulletHellGame.cs`). The demo is maintained separately.
Install the matching bridge package, define `UNITY_CLI_RUNTIME` for the target
and use a Development Build. Set `SAMPLE` to the absolute path of
`docs/examples/BulletHellAgent`, the directory containing
[BulletHellAgent.cs](docs/examples/BulletHellAgent/BulletHellAgent.cs).
Run these commands from the app root.

```sh
git apply --check "$SAMPLE/game.patch" && git apply "$SAMPLE/game.patch"
cp "$SAMPLE/BulletHellAgent.cs" Assets/Demos/BulletHell/
```

Build and open the BulletHell scene. Leave the controls untouched while running.
The patch shares movement clamping, firing, enemy motion and collision code with
manual play. The agent replaces drag input and uses a trial-relative clock.
Each trial resets the ship, health, score, bullets and timers. The seed selects
enemy phases and first fire times. Speed and density are both 2×. Survive the
frame limit without a hit to succeed. The policy chooses a horizontal position
with clearance from visible bullets. One drag can be applied per input frame.

```sh
unity-cli --target player raw bullet_agent_start --json '{"mode":"Batch","scope":"player","delays":"0,2,30","firstSeed":42,"repetitions":2,"frames":240}'
unity-cli --target player raw bullet_agent_results --json '{}'
# After running becomes false, save the summary and one gzipped JSON Lines file per trial.
python3 "$SAMPLE/collect.py" run-1
# Inspect a page directly.
unity-cli --target player raw bullet_agent_trace --json '{"trial":0,"offset":0,"limit":64}'
```

Each line is a trace page with whole-trial statistics in milliseconds.
The first row has no previous frame, so its interval is excluded.
Use `bullet_agent_stop` with `{}` to interrupt a run. Collect before starting
another run or leaving the scene. Stopped and errored trials retain their traces
and are excluded from rates. A timeout counts as failure. Results measure this
bot only. Different frame times and screen dimensions can change outcomes even
with the same enemy seeds.

#### Adapting the runner

Implement `IAgentScenario<T>` and create one `AgentRun<T>` in a Player custom
tool. Supply a fresh policy per trial and call `Tick()` once per Update.
The runner calls Restore, observes before acting and calls Advance once per
frame. Return Success or Failure from Advance to end early. Both modes use
the Unity loop. Realtime Agent requires timeScale 1. Batch groups trials
without requiring accelerated simulation. No network calls are needed between
start and completion.

- Select one scope per run. Player receives ship and bullet positions plus field
  size. Full additionally exposes internal bullet directions in this adapter.
  The example policy uses the same positional fields in both cases.
  Pass snapshots only. Future access is prohibited and `forbidFuture=false`
  is rejected. Game adapters and policies are trusted in-process code. A policy
  reading Unity globals directly would invalidate the recorded constraints.
- `observeEvery` and `inputEvery` default to one frame. The latest eligible
  decision replaces older ones. `sourceFrame` identifies the observation used
  for each applied input. Delays count Unity frames starting at zero.
- Each normalized axis receives seeded uniform noise in ±`error` (default 0),
  is clamped to [0,1] and rounded to a multiple of 1/`precision` (default 1000).
  Set `maxSimultaneous` in AgentSettings for games supporting 1–10 inputs.
- Use up to 64 distinct delays, 256 total trials, 10000 frames per trial
  and 36000 total planned frames. Each condition repeats the same seed sequence.
  The trace budget is 16.67 ms. `bridgeMs` estimates policy and recording
  overhead excluding the game step.

### Frame-scheduled input

Use matching CLI and Bridge builds that expose frame scheduling. The
installed 0.22.0 CLI predates this schema. In Play Mode or a Development
Player, enable the Input System and select **Process Events In Dynamic
Update**. Legacy Input Manager games cannot receive these inputs.
Use the Player setup above, or omit `--target player` to address the Editor.

```sh
unity-cli --target player raw create_input_sequence --json '{
  "clock":"render","mode":"Replay","sequence":[
    {"frameOffset":0,"type":"keyboard","params":{"action":"press","key":"J"}},
    {"frameOffset":1,"type":"keyboard","params":{"action":"release","key":"J"}},
    {"frameOffset":2,"type":"keyboard","params":{"action":"press","key":"J","holdSeconds":0.1}}
  ]}'
# Replace ID with the returned sequenceId.
unity-cli --target player raw create_input_sequence --json '{"operation":"status","sequenceId":"ID"}'
unity-cli --target player raw create_input_sequence --json '{"operation":"cancel","sequenceId":"ID"}'
```

The receipt is immediate. Supply 1–1024 steps in nondecreasing offset
order. Zero means the first available Dynamic update after acceptance.
Equal offsets share one frame. If an update is missed, later groups stay
separate and `late` identifies delayed changes. Physics ticks, custom ticks
and manual updates cannot be scheduled. The default mode is Replay.

The Player also accepts individual commands for the next Dynamic update.
Use the same action parameters inside each sequence step.

| Player tool | Step type | Actions |
| --- | --- | --- |
| `input_keyboard` | keyboard | press, release |
| `input_mouse` | mouse | move, scroll, button, click |
| `input_touch` | touch | tap, swipe |
| `input_gamepad` | gamepad | button, stick, trigger |

For buttons set `buttonAction` to `press` or `release`. Touch IDs start at
zero. Swipe duration uses milliseconds and `holdSeconds` uses real seconds.
Use virtual device bindings in the game. Status reports `requestedFrame`,
`appliedFrame` and an optional `consumedFrame` for each change. Subscribe to
`FrameTrace.ScheduledInputApplied` to retain IDs and call `FrameTrace.Consumed(id)`
when game code reads the state. Use negative IDs for bridge-generated
changes and positive IDs for game-generated markers.

Completion means the last step's starting state was applied. Gestures and
timed releases continue after completion. Cancellation discards pending
steps, then releases only controls still owned by that sequence at the next
Dynamic update. Query again to see `cancelRelease` entries and the remaining
`held` controls. Join changes to the frame trace by input ID. The scheduler
keeps up to 128 sequences, evicting finished entries without held controls
first. Check `droppedMovements` for omitted long-swipe history in status.

For existing Editor calls, omit frame offsets and clock. `delayBetween`
still defaults to 100 ms. The Editor keeps updating, then returns
`results`, `totalSteps`, `delayBetween` and `totalDurationMs` after the last
step starts. Do not mix millisecond delays and frame offsets.

### Input replay and Step mode

Record a cooperating game's inputs, replay them at normal speed and find the
first frame whose state differs. Step mode holds the game and advances exactly
the requested frames. Use matching CLI and Bridge builds that include these features.

#### Step in the Editor

This works for any game in Play Mode. Pause first, reserve input if needed,
then advance.

```sh
unity-cli raw pause_game --json '{}'
unity-cli raw create_input_sequence --json '{"clock":"render","mode":"Step","sequence":[
  {"frameOffset":0,"type":"keyboard","params":{"action":"press","key":"J"}},
  {"frameOffset":1,"type":"keyboard","params":{"action":"release","key":"J"}}]}'
unity-cli raw step_game --json '{"frames":1}'
```

`pause_game` toggles, so check `isPaused` in its reply. `step_game` accepts
1–1000 frames, returns each Unity frame number and stays paused. Offset zero
applies in the next stepped frame. Compare `frames` with `appliedFrame` in the
sequence status. Inspect the scene between steps with the usual tools.

#### Record, replay and step in a Player

Built-in Player tools never control time. The game must cooperate through
`IReplayScenario` and its own custom tools. Setting `timeScale` to zero is not
enough. Copy [ReplaySampleGame.cs](docs/examples/FrameReplay/ReplaySampleGame.cs)
into a project set up as described above, enable the Input System with dynamic
updates, add the component to an object in the scene and build.

```sh
unity-cli --target player raw replay_record --json '{"seed":42,"frames":300}'
# Play, or schedule input with create_input_sequence. Wait until running is false.
unity-cli --target player raw replay_results --json '{}'
unity-cli --target player --output json raw replay_export --json '{}' > recording.json
unity-cli --target player raw replay_play --json '{}'
unity-cli --target player raw replay_results --json '{}'

unity-cli --target player raw replay_step_start --json '{"seed":42,"frames":60}'
unity-cli --target player raw replay_step --json '{"frames":1,"inputs":"[{\"frameOffset\":0,\"type\":\"keyboard\",\"params\":{\"action\":\"press\",\"key\":\"J\"}}]"}'
unity-cli --target player raw replay_results --json '{}'
```

`comparison.verdict` is `match`, `diverged` or `incomplete`. For a divergence,
`firstDivergence` gives the logical frame, its kind (`input`, `state` or
`length`) and both hashes. Frame 0 is the initialized state and frame 1 the
first update. `replay_play` with `perturbFrame` changes the state at that frame
to demonstrate detection. `replay_frames` maps logical to Unity render frames.
A step request is complete when `pendingFrames` is zero.

To check a later launch of the same build, pass the `data` object from
`recording.json` as a JSON string to `replay_import`, then call `replay_play`.
Recordings from another build or platform are rejected.

#### Adapting a game

Implement `IReplayScenario`, call `Tick()` once per Update and let only
`Advance` change the game during a run.

- Restore everything from the seed. Advance once by the supplied fixed
  `deltaTime`. Do not use `Time.deltaTime`, `Time.time`, unseeded random values
  or asynchronous results.
- Read devices only in `ReadInput`. Replay supplies the recorded values instead.
- Hash every value that affects later updates. Omitted state is not checked.
- `seedManaged` and `wallClockIndependent` are stored under `declaredByGame`.
  They are claims by the game. unity-cli records, replays and compares, while
  determinism remains the game's responsibility.
- A run holds up to 36000 frames and 16 input values per frame. The default step is 1/60 s.
  Use `ReplayRecording.Compare` to compare two recordings directly.

Recording and replay follow real time and run up to eight updates per render
frame to catch up. `equalSpeedEvidence` is true only for a completed Replay-mode
run with `timeScale` 1 that stayed below that limit. It is always false for Step.
`comparison.baselineMode` shows when a replay used a Step recording. Step rejects
`holdSeconds` and swipes because they depend on real time.

## Android Development Player over USB

Use a CLI and Bridge that support the Android device target. Check
`unity-cli --help` for `--target device` and `unity-cli tool schema build_player`
for `Android`. Install Android Build Support with SDK, NDK and OpenJDK.
Use the same adb as Unity. Set `UNITY_CLI_ADB_PATH` to the executable, or
use `ANDROID_HOME`, `ANDROID_SDK_ROOT` or your PATH.

1. Connect the phone by USB, enable USB debugging and accept the RSA prompt.
   Check for `device` in `adb devices -l`.
2. Switch the Editor to Android, set a unique application ID, allow Internet
   access for loopback sockets and add `UNITY_CLI_RUNTIME` to Android's
   Scripting Define Symbols. Save the scene.
3. Run these commands from the project directory. Supply your scene path
   and a fresh absolute APK output directory on the Editor host.

```sh
unity-cli --target device doctor
unity-cli raw build_player --json '{"target":"Android","development":true,"scenes":["Assets/Scenes/SampleScene.unity"],"outputPath":"/Users/me/Builds/android-001/Game.apk"}'
unity-cli raw get_build_status --json '{"buildId":"REPLACE_WITH_JOB_ID"}'
```

Poll until the job succeeds. Install the APK using
`adb -s SERIAL install /Users/me/Builds/android-001/Game.apk` and open the app.
Keep the device unlocked and the app in the foreground.

```sh
unity-cli devices
unity-cli --target device --device SERIAL system ping
unity-cli --target device --device SERIAL tool list
unity-cli --target device --device SERIAL raw get_hierarchy --json '{}'
unity-cli devices forget SERIAL
```

Replace `SERIAL` with the adb serial. Use `--project-path` for ambiguous builds.
When several of your Development Players run on the same trusted Android
device, check the package's current PID with `adb -s SERIAL shell pidof com.example.b`.
Read the actual port from that process's latest `Runtime bridge listening on`
startup message. A wrong port can send the first authenticated ping to another
app. Do not guess the port from launch order.

```sh
unity-cli --target device --device SERIAL --device-package com.example.b --device-port 6401 system ping
```

Repeat both options for each command. The device port must be 6400–6420.
This uses a temporary forward, leaves the saved device entry untouched and
never tries another port or build on failure. Without these options, multiple
known running apps or a saved forward for another build require explicit selection.

For automatic discovery the CLI forwards a local port to the Player's loopback
listener, reuses it and recreates it if lost. `devices forget SERIAL` removes that forwarding and
the saved device entry. The host keeps private build records in
`~/.unity-cli/builds/`. Reinstall after rebuilding to match the new token.
Keep these APKs private. Disable Development Build for distribution.

For a repeatable test, run `python3 scripts/e2e-android-device.py --help`.
See the [Android device contract](specs/player/android-device.md).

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

- [Tool guide](#tool-guide) and [specification index](specs/README.md)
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

## Tool guide

Use `unity-cli tool list --category scenes` to find tools and
`unity-cli tool schema create_scene` to inspect their arguments.
Browse the [category index](specs/README.md#tool-catalog) or jump to
[commands](#command-groups-typed-subcommands), [runtime tools](#runtime-tool-guide),
[packages](#unitypackage-and-asset-store-cache), [custom tools](#extending-with-project-local-tools),
[Reference Cache](#reference-cache) or [examples](README.md#v013v015-executable-examples).

## JSON Results and Exit Codes

`--output json` writes one result envelope to stdout for both success and failure.
Diagnostics go to stderr. Tool-specific fields in this catalog are relative to
`data`; successful arrays (including `tool list` and `batch`) are also inside
`data`. `--help` and `--version` retain their normal informational output.

```json
{"success":true,"command":"system ping","data":{"message":"pong"},"errors":[],"warnings":[]}
```

```json
{"success":false,"command":"system ping","data":null,"errors":[{"code":"EDITOR_UNREACHABLE","message":"Could not connect to the Editor"}],"warnings":[]}
```

| Exit | Meaning | Automation action |
| --- | --- | --- |
| 0 | Success | Read `data` |
| 1 | General failure | Inspect `errors` and diagnostics |
| 2 | Invalid arguments (`INVALID_ARGUMENT`) | Correct the command or JSON; do not retry unchanged |
| 3 | Authentication failure (`UNAUTHORIZED`) | Correct credentials before retrying |
| 4 | Unmet precondition | Correct Editor/project settings or required capabilities |
| 6 | Operation failed, potentially retryable | Inspect the preserved Bridge code; retry only when the operation is safe |
| 7 | Editor unreachable (`EDITOR_UNREACHABLE`, `EDITOR_NOT_FOUND`) | Diagnose the target with `doctor`, then reconnect |
| 8 | Completed test run failed (`TEST_FAILED`) | Inspect `data.failures` and fix the tests/product |
| 130 | SIGINT | Interrupted |
| 143 | SIGTERM | Terminated |

Bridge failure codes are preserved verbatim in `errors[].code` and the original
failure payload is retained in `data` (including `details`). Errors without a
Bridge code use `OPERATION_FAILED`, except failed C# evaluations, which use
[`EVAL_*` codes](docs/editor-eval.md#results). Response timeouts use `TIMEOUT` (exit 6);
connection failures use `EDITOR_UNREACHABLE` (exit 7). A timeout does not prove
that an operation was not executed: poll its job/request ID before resubmitting.
`AMBIGUOUS_EDITOR` retains exit 6 and lists candidates in `data.candidates`.

`run_tests` starts an asynchronous job and normally exits 0. Poll
`get_test_status` until `data.status == "completed"`: the final poll exits 8 if
tests failed, or 0 if all tests passed. Starting a run is not evidence of a pass.
The signal codes are the standard shell statuses for signal termination;
abruptly terminated processes may not emit a result envelope.

Migration: use `jq '.data'` or `json.loads(stdout)["data"]` at the CLI boundary,
then read the existing tool fields. Check the exit status and `success` before
using a result. Do not treat the absence of stderr text as success.

## Command Groups (Typed Subcommands)

| Group       | Subcommands                                             |
| ----------- | ------------------------------------------------------- |
| `raw`       | (direct tool invocation)                                |
| `tool`      | `list`, `schema`, `call`                                |
| `system`    | `ping`                                                  |
| `editor`    | `eval`, `eval-status`, `eval-stats`                     |
| `scene`     | `create`                                                |
| `package`   | `import`, `cache-*`, `import-status`, `asset-store-*`   |
| `instances` | `list`, `set-active`                                    |
| `cli`       | `install`, `doctor`                                     |
| `lsp`       | `install`, `doctor`                                     |
| `lspd`      | `start`, `stop`, `status`                               |
| `unityd`    | `start`, `stop`, `status`                               |
| `doctor`    | (connection diagnosis)                                  |
| `batch`     | (batch command execution)                               |

Use `raw` for full command coverage when no typed subcommand exists.

Tool discovery:

- `tool list [--query <text>] [--category <name>] [--compact | --names-only] [--limit N] [--offset N]`
- `--query` matches tool names and one-line descriptions case-insensitively.
- `--category` accepts a `### ...` heading of this catalog (plus `Reference Cache`) or its slug: `scenes`, `gameobjects`, `components`, `animator`, `timeline`, `prefabs`, `assets`, `visual-effect-graph`, `addressables`, `code-lsp`, `input-system`, `ui`, `playback-testing`, `player-builds`, `profiler`, `editor`, `screenshots-video`, `system`, `reference-cache`.
- JSON `data` is an array of tool descriptors: `name`, `description`, `params_schema`, `response_schema`, `executor`, `mutating`, and `source` (`builtin` or `custom`). `params_schema` describes the argument object.
- `--compact` returns only `{name, description}` entries. `--names-only` returns an array of names; the two flags are mutually exclusive. Text output remains one name per line, or name/description with `--compact`.
- A connected Editor contributes its project-local tools. `--category custom` selects these tools. Filtering and pagination apply after merging; builtins keep catalog order, followed by custom names sorted alphabetically.
- Offline discovery and older Bridges without `list_tools` retain the builtin catalog. Authentication errors and invalid discovery responses are reported, not silently hidden. Custom tools require the target Editor to be connected.
- Category membership is checked against this file by `tool_index_matches_docs_headings`; keep the tool tables in sync when adding tools.

```bash
unity-cli tool list --query screenshot --compact --output json
unity-cli tool list --category scenes --output json
unity-cli tool list --category custom --output json
unity-cli tool list --names-only --output json | jq -r '.data[]'
```

**Migration (next minor release, alongside the #441 JSON envelope change):**
consumers that previously read a name from each `data[]` item must now read
`.data[].name`, or add `--names-only` and keep `.data[]`. Consumers predating the
envelope must first unwrap `data`. For MCP, map `params_schema` to `inputSchema`.
`tool schema <name>` returns the same descriptor shape for builtin and custom
tools; `tool schema` returns `{tools: [...]}` inside `data`.

Managed binary notes:

- `cli install` downloads or refreshes the managed `unity-cli` copy under `UNITY_CLI_TOOLS_ROOT` (or the OS default tools directory).
- `cli doctor` reports the managed `unity-cli` path, local version, latest release metadata, and whether an update is pending.
- `unityd` and `lspd` automatically refresh managed binaries on daemon startup without an interactive confirmation step.

Connection diagnosis:

- `doctor [--project-path <dir>]` explains why the bridge is unreachable. It checks the Unity Editor process for the project, `Packages/manifest.json` (`com.akiojin.unity-cli-bridge` presence and version), the Editor.log (Safe Mode and `file(line,col): error CSxxxx` compile errors), the configured port (`--port` / `UNITY_CLI_PORT`, then `ProjectSettings/UnityCliBridgeSettings.asset`, then the default) and the process holding it, and socket permission errors.
- The JSON `diagnosis` is one of `OK`, `SAFE_MODE`, `COMPILE_ERRORS`, `BRIDGE_NOT_INSTALLED`, `PORT_IN_USE` (with `port.listenerPid`), `EDITOR_NOT_RUNNING`, `SANDBOX_BLOCKED`, or `BRIDGE_NOT_RESPONDING`, plus a `recovery` hint. The command exits 0 so the report is always readable.
- Connection failures from other commands point to `unity-cli doctor --output json`.

Global options:

- `--output text|json`
- `--dry-run` (skip mutating tools and return execution plan)

The [built-in catalog](specs/README.md#tool-catalog) covers 145 runtime/local tools and 11 Reference Cache tools. Project-local tools are discovered at runtime.

## Runtime tool guide

Select a category for the full list of tools and their contracts. Add `--names-only` to print just the names.

| Category | List tools |
| --- | --- |
| [Scenes](specs/tools/tools-scenes.md) | `unity-cli tool list --category scenes` |
| [GameObjects](specs/tools/tools-gameobjects.md) | `unity-cli tool list --category gameobjects` |
| [Components](specs/tools/tools-components.md) | `unity-cli tool list --category components` |
| [Animator](specs/tools/tools-animator.md) | `unity-cli tool list --category animator` |
| [Timeline](specs/tools/tools-timeline.md) | `unity-cli tool list --category timeline` |
| [Prefabs](specs/tools/tools-prefabs.md) | `unity-cli tool list --category prefabs` |
| [Assets](specs/tools/tools-assets.md) | `unity-cli tool list --category assets` |
| [Visual Effect Graph](specs/tools/tools-visual-effect-graph.md) | `unity-cli tool list --category visual-effect-graph` |
| [Addressables](specs/tools/tools-addressables.md) | `unity-cli tool list --category addressables` |
| [Code / LSP](specs/tools/tools-code-lsp.md) | `unity-cli tool list --category code-lsp` |
| [Input System](specs/tools/tools-input-system.md) | `unity-cli tool list --category input-system` |
| [UI](specs/tools/tools-ui.md) | `unity-cli tool list --category ui` |
| [Playback & Testing](specs/tools/tools-playback-testing.md) | `unity-cli tool list --category playback-testing` |
| [Player Builds](specs/tools/tools-player-builds.md) | `unity-cli tool list --category player-builds` |
| [Profiler](specs/tools/tools-profiler.md) | `unity-cli tool list --category profiler` |
| [Editor](specs/tools/tools-editor.md) | `unity-cli tool list --category editor` |
| [Screenshots & Video](specs/tools/tools-screenshots-video.md) | `unity-cli tool list --category screenshots-video` |
| [System](specs/tools/tools-system.md) | `unity-cli tool list --category system` |

### Scene baking

Use `start_scene_bake` with a `target` of `lighting`, `navmesh-legacy`,
`navmesh-surface`, or `occlusion`, and the saved active `scenePath`. Save scene
edits first and load only the target scene. Surface baking additionally requires
`surfacePath`, the hierarchy path of a GameObject with a NavMeshSurface component
from `com.unity.ai.navigation`.
Use a single navigation backend in a scene: mixed legacy data and Surface data
are rejected so that an older NavMesh cannot make a new bake appear usable.

```bash
unity-cli tool call start_scene_bake --json '{"target":"lighting","scenePath":"Assets/Scenes/Level.unity"}'
unity-cli tool call start_scene_bake --json '{"target":"navmesh-surface","scenePath":"Assets/Scenes/Level.unity","surfacePath":"/Navigation"}'
unity-cli tool call get_scene_bake_status --json '{"jobId":"<returned-job-id>"}'
```

Starting a job is not completion. Poll the returned `jobId` until `status` is
`succeeded` or `failed`. A successful job reports saved `artifacts` and verification
results; failure reports a reason/code, including missing output. Lighting verifies
lightmaps and scene lighting data; NavMesh verifies generated data and navigation
queries; Occlusion verifies saved data assigned to the scene. Each response identifies
the selected backend and Unity version. Jobs are exclusive, and interruption by an
assembly reload is a failure. Keep the target scene loaded while a job runs.

This operation rebuilds the selected bake output. Use the target's normal Unity
settings and eligible static geometry; missing packages, invalid settings, unsupported
environments, and empty output must be addressed before retrying.

### Timeline

Discover these tools with `unity-cli tool list` and inspect parameters with
`unity-cli tool schema get_timeline` or `unity-cli tool schema manage_timeline`.
Both `unity-cli tool call` and `unity-cli raw` accept the tool names.

`get_timeline` requires `assetPath` (a project asset path such as
`Assets/Timelines/Intro.playable`) or `directorPath` (the full hierarchy path of a
GameObject with a PlayableDirector, such as `/Root/Director`). Use full hierarchy
paths for `directorPath` and `animatorPath`; ambiguous object names are rejected.
Inspection includes unsupported tracks, while editing supports only top-level
`AnimationTrack` objects. Group tracks, subtracks, override/infinite tracks,
non-animation clips, and other track types are outside the editing scope.

`manage_timeline` accepts these actions and required parameters:

| Action | Required parameters (in addition to `action`) |
| ------ | ------------------------------------------ |
| `create_asset` | `assetPath` |
| `assign_director` | `assetPath`, `directorPath` |
| `create_track` | `assetPath`, `trackName` (`trackType` defaults to `AnimationTrack`) |
| `delete_track` | `assetPath`, `trackId` |
| `add_clip` | `assetPath`, `trackId`, `animationClipPath`, `start`, `duration` |
| `update_clip` | `assetPath`, `trackId`, `clipIndex`, `expectedClip`; provide updated `animationClipPath`, `start`, or `duration` |
| `remove_clip` | `assetPath`, `trackId`, `clipIndex`, `expectedClip` |
| `set_binding` | `directorPath`, `trackId`, `animatorPath` |
| `clear_binding` | `directorPath`, `trackId` |
| `evaluate` | `directorPath`, `time` |

Use the stable `trackId` (`GUID:localID`) returned by inspection, rather than a
track name. `clipIndex` is zero-based and may change after edits. For update and
remove operations, pass `expectedClip` with the inspected `animationClipPath`,
`start`, and `duration`; a stale index or mismatching clip snapshot is rejected.
Re-read `get_timeline` after each edit before targeting another clip.
Times are seconds: `start` and `time` must be finite and nonnegative; `duration`
must be finite and positive. Each time value, including those in `expectedClip`,
must be at most 1,000,000 seconds; larger values fail with `INVALID_TIME`.
The Unity bridge validates these constraints and
action-specific editing restrictions before mutation.

Asset changes save automatically. Editing a shared Timeline asset affects every
director using it. Director assignment and bindings mark the scene dirty; call
`save_scene` explicitly to persist scene changes. `evaluate` evaluates the
director at the requested time without entering Play Mode. Mutating Timeline
calls participate in `--dry-run` and are skipped without contacting Unity.

```bash
unity-cli tool call get_timeline --json '{"assetPath":"Assets/Timelines/Intro.playable"}'
unity-cli tool call manage_timeline --json '{"action":"create_asset","assetPath":"Assets/Timelines/Intro.playable"}'
unity-cli tool call manage_timeline --json '{"action":"assign_director","assetPath":"Assets/Timelines/Intro.playable","directorPath":"/Root/Director"}'
unity-cli tool call manage_timeline --json '{"action":"evaluate","directorPath":"/Root/Director","time":0.5}'
```

### Prefabs

Prefab inheritance and overrides:

- Variant creation uses the existing tools: `instantiate_prefab` the base, then
  pass that connected scene instance root to `create_prefab` with a new
  `prefabPath`. Unity saves it as an inherited Variant and connects that scene
  object to the Variant. Do not unpack the source first. Base asset edits
  propagate to fields that the Variant does not override. Keep `overwrite`
  unset to protect existing destinations.
- `get_prefab_overrides` takes a scene instance root `gameObjectPath`, including
  inactive objects. The JSON contains `properties` (`instanceId`, `propertyPath`,
  `propertyType`, `isDefaultOverride`), `objects`, `addedComponents`,
  `removedComponents` (`instanceId` of the containing object, `assetComponentId`,
  `type`, `assetPath`), and `applyTargets` (immediate Variant through its ancestors).
  IDs belong to the current Editor session; list again after reload or mutation.
- `manage_prefab_overrides` requires `gameObjectPath`, `action: apply|revert`, and
  `scope: all|property|object|added_component|removed_component`. Apply also requires
  `assetPath` from `applyTargets`, making the destination explicit. Individual
  scopes require `instanceId` from the listing; `property` additionally requires
  `propertyPath`, and `removed_component` requires `assetComponentId`. Revert restores
  the immediate source and does not accept `assetPath`. Applying to an ancestor
  rejects objects that exist only in a derived Variant. Whole-instance operations
  also handle added/removed GameObjects. Default root position/rotation overrides
  are not applied; individual apply rejects them as `DEFAULT_OVERRIDE`.
- `unpack_prefab` requires `gameObjectPath` and `mode: Outermost|Completely`.
  Outermost removes the selected outer connection while preserving nested Prefabs
  (and the base connection of a Variant). Completely removes every connection in
  that hierarchy. Inspect `isPartOfPrefabInstance` and `connectedObjectCount` in the
  response; a completely unpacked hierarchy reports `false` and `0`.
- Override and unpack writes require Edit Mode. Instance changes mark the scene dirty; save the
  scene to persist them. Asset apply saves the changed Prefab. Existing
  `save_prefab` remains available for Prefab Mode and immediate-source apply.

```bash
unity-cli raw instantiate_prefab --json '{"prefabPath":"Assets/Prefabs/Player.prefab","name":"ArmoredPlayer"}'
unity-cli raw create_prefab --json '{"gameObjectPath":"/ArmoredPlayer","prefabPath":"Assets/Prefabs/ArmoredPlayer.prefab"}'
unity-cli raw get_prefab_overrides --json '{"gameObjectPath":"/ArmoredPlayer"}'
# Replace instanceId with the component ID returned above.
unity-cli raw manage_prefab_overrides --json '{"gameObjectPath":"/ArmoredPlayer","action":"apply","scope":"property","instanceId":1234,"propertyPath":"m_Mass","assetPath":"Assets/Prefabs/ArmoredPlayer.prefab"}'
unity-cli raw manage_prefab_overrides --json '{"gameObjectPath":"/ArmoredPlayer","action":"revert","scope":"all"}'
unity-cli raw unpack_prefab --json '{"gameObjectPath":"/ArmoredPlayer","mode":"Completely"}'
```

Real Editor acceptance (isolated macOS projects, CLI calls, persisted values and
connection assertions; logs and counts are saved to `results.json`):

```bash
cargo build --bin unity-cli
python3 scripts/e2e-prefab.py --launch --editmode --versions 6000.3.25f1,2022.3.62f3 --output /tmp/prefab-e2e
```

### Code / LSP

The C# write tools keep the file encoding of an existing file: its byte order
mark (present or absent) and, when the file uses a single newline convention
(LF or CRLF), that convention for the whole saved text. New files from
`create_csharp_file` and `create_class` are UTF-8 without a BOM and keep the
newlines of the given text.

Every C# write tool returns `changedSymbols`, a list of slash-separated name
paths in the form `get_symbols` reports (`ResultText/SoloBest`). The
symbol-scoped tools (`rename_symbol`, `replace_symbol_body`,
`insert_before_symbol`, `insert_after_symbol`, `remove_symbol`) report the
symbol they targeted; `rename_symbol` reports the new name. The whole-file
tools (`write_csharp_file`, `create_csharp_file`, `apply_csharp_edits`) compare
the declarations of each file before and after, in previews (`apply: false`) as
well, and report the symbols that were added, removed, or changed. A rename
done through a whole-file write appears as the new name path and the old one. A
type is listed only when its own declaration changed (modifiers, base list,
attributes), not when one of its members did. Whitespace-only and comment-only
rewrites change `changedFiles` but leave `changedSymbols` empty. Overloads
share one name path.

`hot_reload` changes the body of existing methods while Play Mode keeps running
(scene, objects and field values are preserved; the `.cs` file on disk is not
modified). Prerequisites: the optional FastScriptReload 1.8.0 package installed
in the project with its auto and on-demand reload disabled, and a Mono Editor
(Unity 2022.3+) on x64 or Apple Silicon macOS. `hot_reload_status` returns
`supported`, `code` (`HOT_RELOAD_PACKAGE_MISSING`,
`HOT_RELOAD_PLATFORM_UNSUPPORTED`) and the verified `appliedRevision`. Flow:
`begin` with the script path, `apply` with the complete candidate source and
the last `appliedRevision`, `recover` to stop Play and recompile. See
[hot-reload.md](docs/hot-reload.md) for limits and recovery.

### Input System

For `input_gamepad` with `action: "stick"`, `x` and `y` are **processed
individual axis values**, clamped independently to `[-1, 1]`. On the standard
Gamepad layout, `leftStick.x.ReadValue()` / `leftStick.y.ReadValue()` (or the
right-stick equivalents) match those values, including single-axis input.
The bridge compensates once for the axis deadzone using the current Input
System `defaultDeadzoneMin` / `defaultDeadzoneMax` settings. The response and
simulated-state snapshot also use the clamped values.

`stick.ReadUnprocessedValue()` returns the compensated device values, not the
requested values. `stick.ReadValue()` applies Unity's radial stick deadzone,
so its Vector2 components can differ from the individual axis readings on
diagonals. For example, `(1, 1)` gives individual axes `(1, 1)` while the
Vector2 is approximately `(0.7071, 0.7071)`. Custom control/action processors
can further change readings and are not inverted by this command.

### Player Builds

`build_player` requires `target` (`StandaloneWindows64`, `StandaloneOSX`, `Android` or `iOS`),
`scenes` (a nonempty array of scene asset paths), and `outputPath` (the executable
or app path, for example `C:/Builds/Player/Player.exe` or `/Users/me/Builds/Player/Player.app`).
The optional `development` boolean defaults to `false`.
For Android, use an absolute `.apk` or `.aab` path. Use an APK for direct installation.
For iOS, use an absolute `.app` path on a Mac with Xcode and iOS Build Support.
Configure the Apple Developer Team ID in Player Settings. Unity exports into a
sibling `Xcode` directory. The build invokes xcodebuild with automatic signing
and provisioning updates, then verifies the signed device app with codesign.
Installation and launch are separate steps. Enable `UNITY_CLI_RUNTIME` for iOS
and set `development` to true to include the device bridge.
Invoke these tools through `raw` or `tool call`; no dedicated subcommand is required.

The target must already be active in the Editor and its build support module must
be installed. The Editor must not be compiling, playing, or updating assets.
The output path's parent directory must be new or empty. The tool does not switch targets,
write project or scene build settings, or overwrite existing output. Unity's build
pipeline and project build callbacks can update settings; `changedProjectSettings`
lists the changed files under `ProjectSettings/` in the completed result.
Output under Assets, Packages, ProjectSettings, Library, or symbolic-link ancestors is rejected.
Paths refer to
the **Unity Editor host**, including when the CLI runs on another machine.

The initial response returns a `buildId`. Poll `get_build_status` with the required
`buildId` string for `state` in the CLI response: `queued`, `running`, `succeeded`, `failed`,
`interrupted`, or `cancelled` (failure snapshots are in `details` on the error envelope).
The completed report includes `reportResult`, `totalErrors`,
`totalWarnings`, `errors`, `warnings`, `durationSeconds`, `outputPath`, and
`artifacts` (an array of artifact paths). A failed, interrupted, or cancelled build status produces a
non-success CLI exit; accepting a queued build does not mean the build succeeded.
`get_build_status` is read-only, including under `--dry-run`.
Report result and counts are null if Unity never produced a report. The latest
build survives Editor restart; up to 16 recent jobs are retained during a session.

`cancel_build` takes the same `buildId`. Like `get_build_status` it is answered while
a build is queued or running (every other command gets `BUILD_BUSY`).

- A `queued` build is cancelled at once: it never starts, the response reports
  `state: "cancelled"`, and the bridge accepts commands again.
- A `running` build cannot be aborted from outside, because Unity has no API for it.
  The response reports `state: "running"` with `cancelRequested: true`, and the build
  is failed at the next checkpoint Unity reaches: before the build starts, after the
  Player scripts are compiled, or before a scene is processed. Later phases (for
  example IL2CPP C++ compilation) run to the end; a build that finishes anyway keeps
  its real result. Keep polling `get_build_status`.
- A cancelled build reports `BUILD_CANCELLED` from `get_build_status`. Partial output
  may remain in the output directory; use a new directory for the next build.
- Cancelling a build that already finished changes nothing and returns its snapshot.

#### iOS Player over USB

See the [iOS build, installation and troubleshooting guide](README.md#ios-development-player-over-usb)
and the [USB device specification](specs/player/ios-device.md).

### Editor

Manage a **local** Unity Editor from a stopped project:

```bash
unity-cli editor open --project-path /path/to/project --wait-ready 300
unity-cli system ping --project-path /path/to/project
unity-cli editor status --project-path /path/to/project --output json
unity-cli editor close --project-path /path/to/project

# Keep an Editor running in batch mode, without a graphics device.
unity-cli editor open --project-path /path/to/project --headless --wait-ready 300
unity-cli raw get_hierarchy --project-path /path/to/project --json '{}'
unity-cli editor close --project-path /path/to/project
```

`open` reads `ProjectSettings/ProjectVersion.txt` and resolves that exact Editor
under Unity Hub's default macOS, Windows or Linux installation directory.
`UNITY_EDITOR_PATH` overrides the executable location. An absent version returns
exit code **4** and an instruction to run `unity install <version>`; Editor
installation and licensing remain the official Unity CLI's responsibility.
Install the Bridge in the project first (`unity-cli bridge install`).

Without `--wait-ready`, `open` returns after launching. With it, the command waits
for the target Editor's lockfile and a successful project-matching Bridge ping.
An already running project is reused. A timeout leaves the Editor running for
inspection; use `editor status` and `Logs/unity-cli-editor.log` to diagnose it.
`--headless` adds `-batchmode -nographics`, enables the Bridge batch host, and does
not add `-quit`. It remains running until closed.

`status` returns `stopped`, `starting`, `compiling`, `safe_mode` or `ready`.
`close` refuses dirty scenes with `UNSAVED_SCENES`; save them first or explicitly
use `editor close --force` to discard unsaved changes. It waits until the local
Editor process is absent (bounded by `--timeout-ms`, default 30000).
`--dry-run` on `open` or `close` prints the intended action without launching or
quitting an Editor. Legacy `raw quit_editor` without a `force` parameter retains
its previous unconditional quit behavior; prefer `editor close` for scene protection.

`eval_csharp` reuses compilation references and compiled snippets inside one
Editor domain: repeating identical `code` costs about one ordinary command
(p50 14–25 ms with the Editor frontmost), new source adds one compile, and the
first call after a Domain Reload is the slowest. `get_eval_stats`
(`unity-cli editor eval-stats`) shows the domain's loaded-assembly, cache and
memory counters. Details and the latency budget:
[`editor-eval.md`](docs/editor-eval.md#performance-and-caching).

`read_console` returns the logged text in `message`, with every line of it and never
the stack trace. Add `"includeStackTrace": true` to get the trace in a separate
`stackTrace` field; it is an empty string when Unity recorded none. The `compact`
(default), `json` and `detailed` formats all return it. `plain` returns message
strings only, so it has no field for the trace.

```bash
unity-cli raw read_console --json '{"count":20,"logTypes":["Error","Exception"],"includeStackTrace":true}'
```

`filterText` searches the stack trace as well as the message, whether or not the
trace is returned, so a script name also finds the entries logged from that script.

### Screenshots & Video

Video capture requires the optional `com.unity.recorder` package (4.0 or
newer). Install it through Unity Package Manager when video capture is needed;
the sample `UnityCliBridge` project already includes it. Without Recorder,
video commands return `RECORDER_PACKAGE_MISSING`. Recorder itself installs
Timeline as a dependency; the Bridge no longer requires either package for
unrelated commands.

For `captureMode: "game"`, `includeUI: true` (the default) captures the final
Game frame, including UI Toolkit and Screen Space Overlay canvases, in Edit or
Play mode. Focus the Game View first. The bridge does not change focus or fall
back to camera-only rendering: it returns `GAME_VIEW_NOT_FOCUSED` if the Game
View is not focused, `GAME_CAPTURE_UNAVAILABLE` if graphics/capture is unavailable,
`GAME_CAPTURE_BUSY` for overlapping requests, or `GAME_CAPTURE_TIMEOUT` if no
completed frame arrives within five seconds. Requested `width` / `height` resize
the complete frame; omitted dimensions use the native Game resolution.

Use `includeUI: false` for the existing camera-only capture. It excludes UI
Toolkit and Screen Space Overlay canvases; camera/world-space content keeps
its existing rendering behavior. `scene`, `explorer`, and `window` modes are
unchanged.

When the Editor accepts `capture_screenshot` but does not answer before
`--timeout-ms` (for example, its main thread is blocked by a modal dialog such
as a save prompt or the API Updater), the CLI captures the whole desktop
instead and saves it to `<project>/.unity/capture/image_os_<millis>.png`
(the temp directory outside a Unity project). The result carries
`"fallback": "os"`, `fallbackTool`, and a `note` explaining why.

- macOS: `screencapture` (grant Screen Recording to the terminal, otherwise
  only the wallpaper is captured)
- Windows: PowerShell + GDI (`Graphics.CopyFromScreen`)
- Linux: `grim` / `gnome-screenshot` / `spectacle` on Wayland, `import` /
  `scrot` / `maim` on X11 (first available wins)

Pass `"osFallback": false` to receive the timeout error instead. The flag is
handled by the CLI and never sent to the bridge.

```bash
unity-cli --timeout-ms 5000 raw capture_screenshot --json '{"captureMode":"game"}'
unity-cli raw capture_screenshot --json '{"captureMode":"game","osFallback":false}'
```

## Unitypackage and Asset Store cache

```bash
unity-cli package import /absolute/path/Small.unitypackage --output json
unity-cli package cache-list --cache-path /downloaded/Asset\ Store-5.x --output json
unity-cli package cache-import "Small Package" --output json
unity-cli package cache-import 12345 --cache-path /downloaded/Asset\ Store-5.x --output json
unity-cli package import-status <requestId> --output json
```

These commands call `package_manager` actions `import`, `list_cached`,
`import_cached` and `import_status`. `path` and `cachePath` refer to the machine
running the selected Editor; absolute paths are recommended. Imports are always
noninteractive (`interactive:false`) and can overwrite existing assets. They
return `requestId`, `path`, `status`, `importedAssets` (project-relative paths),
`domainReloads` and `compileState` after import and stable idle compilation.
The existing compilation-state handler supplies diagnostics; compile errors
produce `PACKAGE_IMPORT_FAILED` with that state retained.

The total import wait defaults to 180000 ms; `--timeout-ms` overrides it (1 ms
to 24 hours). Raw/tool/MCP calls can set `timeoutMs` on the import action. A
`PACKAGE_IMPORT_TIMEOUT` failure retains the latest state and `requestId`.
Poll `package import-status <requestId>` on the same Editor to recover. Only
status reads are retried across TCP disconnects; the import is never replayed.
Saved state and explicit request-ID idempotency survive domain reload within
that Editor session. Closing the Editor ends this state.

Cache entries include `id`, `publisher`, `name`, `version`, `path` and byte
`size`. Asset Store gzip-header metadata supplies product IDs, titles and
versions when available. Other packages use a stable hash of their relative
cache path as ID, the publisher folder and filename as names, and
`version:null`. Names match exactly, ignoring case. Duplicate names or IDs fail
with `PACKAGE_AMBIGUOUS` and candidate entries; use an unambiguous listed ID
or import a specific path. A missing cache is an empty list.

Cache precedence is `--cache-path` / `cachePath`, then
`UNITY_CLI_ASSET_STORE_CACHE_PATH`, then the Editor's `ASSETSTORE_CACHE_PATH`
root plus `Asset Store-5.x`, then the OS defaults:

| Editor OS | Default cache directory |
| --- | --- |
| Windows | `%APPDATA%/Unity/Asset Store-5.x` |
| macOS | `~/Library/Unity/Asset Store-5.x` |
| Linux | `~/.local/share/unity3d/Asset Store-5.x` |

For a location changed in Editor Preferences, pass the actual cache directory
explicitly. The standard environment override follows Unity's
[asset-cache configuration](https://docs.unity.com/en-us/engine/7000.0/manual/packages-list/package-manager-caches/upm-config-cache-as).
The cache/import commands operate on downloaded files only. The semi-automatic
workflow below waits for a manual Download; purchasing and authentication remain
outside the CLI.

Errors include `PACKAGE_NOT_FOUND`, `INVALID_UNITYPACKAGE`,
`PACKAGE_IMPORT_BUSY` (another import, Play Mode or compilation),
`PACKAGE_IMPORT_FAILED` and `PACKAGE_IMPORT_NOT_FOUND` for an unknown saved ID.
Corrupt/truncated tar archives, unsupported entries and asset paths outside
`Assets` are rejected before Unity imports anything. Expanded archives are
limited to 16 GiB. Importing a package does not provide rollback.

### Semi-automatic Asset Store acquisition

```bash
# One command: open My Assets, press Download manually in Unity, await import.
unity-cli package asset-store-import 12345 --download-timeout-ms 600000 --timeout-ms 180000 --output json
# Or execute each stage separately:
unity-cli package asset-store-open 12345 --output json
unity-cli package asset-store-wait 12345 --cache-path /downloaded/Asset\ Store-5.x --output json
unity-cli package cache-import 12345 --output json
```

`asset-store-open [name-or-id]` invokes the public
`EditorApplication.ExecuteMenuItem("Window/Package Management/My Assets")` display
menu and `UnityEditor.PackageManager.UI.Window.Open(string)`. It requires a
headed Editor; batch mode or an unavailable menu returns
`ASSET_STORE_UI_UNAVAILABLE`. It never sends input events or presses Download.
The JSON contains `myAssetsOpened:true`, `manualDownloadRequired:true`,
`selection:"requested"` (a numeric product ID supplied or resolved from cache
metadata) or `"unresolved"` (no unique product ID), and
`selectionConfirmed:false`. The public API returns no selection result. If a
target is unknown, not loaded, not owned or not selected, select it in My Assets;
the response does not assert login, ownership or successful selection.
Unresolved names leave My Assets open without guessing a registry package.

`asset-store-wait <name-or-id>` polls the cache on the Editor's machine by exact
case-insensitive metadata product ID/title, or the cache-list fallback ID/name.
An absent cache, unrelated file or incomplete archive keeps
`status:"waiting_download"`; multiple matches fail with `PACKAGE_AMBIGUOUS`.
Only a complete validated `.unitypackage` produces `status:"ready"` and `path`.
An existing complete match is reusable immediately; this is not a forced update.
The command does not open a window or import assets. `--cache-path` and the cache
environment overrides above apply to all three commands.

`--download-timeout-ms` bounds the manual-download wait (default 600000 ms,
range 1–86400000). Expiry returns nonzero with code
`ASSET_STORE_DOWNLOAD_TIMEOUT`, `status:"waiting_download"`, the selector and
last cache state. No import was submitted; retry the wait after completing
Download. `asset-store-import` first opens My Assets, then waits, then submits
the detected path to the existing noninteractive import pipeline exactly once.
Its separate import deadline uses `--timeout-ms` (default 180000 ms), with
`PACKAGE_IMPORT_TIMEOUT`/`requestId` recovery as above. Success returns
`importedAssets` plus the display-stage result under `assetStore`.

Raw/tool/MCP `package_manager` actions are `open_asset_store` (optional
`nameOrId`), `wait_download` and `acquire` (required `nameOrId`); optional
`cachePath`, `downloadTimeoutMs` and `timeoutMs` correspond to the typed flags.
The CLI orchestrates polling/import; the Bridge's `wait_download` is one
read-only cache probe. Download remains manual. No internal API, reflection,
synthetic UI input or Unity account credential access is used.

## Extending with project-local tools

Create `Assets/Editor/ProjectTools.cs` in the target project (or use an
Editor-only assembly referencing `UnityCliBridge.Editor`):

```csharp
using UnityEngine;
using UnityCliBridge.Tools;

public static class ProjectTools
{
    [UnityCliTool("spawn_light", Description = "Create a scene light")]
    public static object SpawnLight([UnityCliArg("GameObject name")] string name,
                                    float intensity = 1f)
    {
        var gameObject = new GameObject(name);
        var light = gameObject.AddComponent<Light>();
        light.intensity = intensity;
        return new { name = gameObject.name, instanceId = gameObject.GetInstanceID() };
    }
}
```

Let the Editor recompile, then run from the project directory or select the
project with `--project-path` / the endpoint with `--host` and `--port`:

```bash
unity-cli raw refresh_assets --json '{}'
unity-cli raw get_compilation_state --json '{}'
unity-cli tool list --category custom --output json
unity-cli tool schema spawn_light --output json
unity-cli raw spawn_light --json '{"name":"Sun"}' --output json
unity-cli raw get_hierarchy --json '{}' --output json
unity-cli raw get_gameobject_details --json '{"path":"/Sun","includeComponents":true}' --output json
```

No CLI rebuild or release is needed. The Editor rebuilds the registry after
each domain load, and discovery reads that registry afresh. Renaming/removing
an attribute takes effect after recompilation. Discovery does not execute user
methods. The Bridge's `list_tools` returns `{tools: [...]}` for custom tools;
the CLI merges these with its builtin catalog.

The public API namespace is **`UnityCliBridge.Tools`**. Methods must be public,
static, synchronous and non-generic. Names match `[a-z][a-z0-9_]*`. Supported
parameter types are `string`, `bool`, `int`, `long`, `float`, `double`, and enums
(case-sensitive named strings). A C# default makes a parameter optional;
otherwise it is required. Only an optional `string` with a `null` default
accepts JSON `null`. `[UnityCliArg]` adds an optional description; names, types
and requiredness come from the method signature. Arrays, arbitrary objects,
`ref`/`out`/`params`, async methods and coroutine methods are not supported.
Return a JSON-serializable value or `void`; avoid returning Unity objects.

Both the CLI and Bridge reject missing, unknown or incorrectly typed arguments
and out-of-range numbers with `INVALID_ARGUMENT` before invoking the method.
Methods run on the existing Unity main-thread queue. Exceptions and result
serialization failures return `CUSTOM_TOOL_FAILED` (CLI exit 6) without
terminating the Editor. A lost response is not automatically retried because
the method may already have changed the project.

`Mutating` defaults to `true`, so `--dry-run` discovers/validates the method but
does not invoke it. Set `[UnityCliTool("read_stats", Mutating = false)]` only
when the method has no side effects. Custom methods are responsible for their
own Undo, persistence and Play Mode behavior, just like other Editor scripts.
Batch commands validate every custom argument object before executing any item.

Builtin names (including CLI-local tools such as `read`) cannot be overridden.
Duplicate custom names reject all conflicting methods. The Editor Console
reports rejected names/signatures with a `CustomTools` warning. For maintainers,
the Bridge reservation list is generated from `TOOL_NAMES` by
`python3 scripts/generate-builtin-tool-names.py`; a Rust test prevents drift.

## Numeric animation curves

`get_animation_curves` takes `clipPath` and an optional exact `binding` filter
(`path`, `component`, `property`). It returns numeric curves with keys and tangent
modes, and a separate `objectReferenceBindings` list. Infinite Constant tangents
are represented as JSON `null`; their mode remains `Constant`.

`edit_animation_curve` requires a real GameObject instance ID in `animationRoot`
and a binding relative to that root. Component names are fully qualified;
properties use Unity's serialized names. Transform `localPosition`,
`localRotation` and `localScale` aliases map to their `m_` names.

```bash
unity-cli raw edit_animation_curve --json '{"clipPath":"Assets/Animations/Move.anim","animationRoot":12345,"binding":{"path":"","component":"UnityEngine.Transform","property":"localPosition.x"},"operation":"set","createIfMissing":true,"keys":[{"time":0,"value":0},{"time":1,"value":2}]}'
unity-cli raw get_animation_curves --json '{"clipPath":"Assets/Animations/Move.anim"}'
```

Replace `12345` with the inspected scene object's instance ID. `set` replaces only
the selected curve. `upsert_keys` changes/adds exact key times on an existing
curve. `remove_keys` takes a nonempty `times` array; `remove_curve` deletes the
binding. Only `set` with `createIfMissing:true` creates a missing clip.

New keys default to Linear. Each key may specify `leftTangentMode` and
`rightTangentMode` as Linear, Constant, Auto, ClampedAuto or Free; omitted settings
on existing keys are retained. Free tangents use finite `inTangent`/`outTangent`
values (zero for a new key when omitted). Time must be finite, nonnegative and
unique after conversion to Unity's float precision; values and supplied tangents
must be finite. Missing removal times are errors. Editing requires a writable
standalone `.anim` under `Assets/`, outside Play Mode. Imported model clips,
object-reference, boolean/enum and discrete bindings are rejected. Unspecified
bindings, events and clip settings are preserved.

Run `scripts/test-animation-curves.sh` for Editor regression tests and
`cargo build --release` followed by `scripts/e2e-animation-curves-batch-host.sh`
for the CLI-to-Editor test (default dedicated port `6473`).

## Audio authoring

`manage_audio_mixer` uses an existing `Assets/` folder and a `.mixer` asset path.
Mutations require Edit Mode; existing assets are never overwritten. Group paths
are exact hierarchy paths, starting at `Master`. Duplicate sibling groups,
duplicate exposed names, and exposing the same parameter twice return errors.

```bash
unity-cli raw manage_audio_mixer --json '{"action":"create","assetPath":"Assets/Game.mixer"}'
unity-cli raw manage_audio_mixer --json '{"action":"add_group","assetPath":"Assets/Game.mixer","parentGroup":"Master","name":"Music"}'
unity-cli raw manage_audio_mixer --json '{"action":"expose_parameter","assetPath":"Assets/Game.mixer","groupPath":"Master/Music","parameter":"Volume","parameterName":"MusicVolume"}'
unity-cli raw manage_audio_mixer --json '{"action":"get","assetPath":"Assets/Game.mixer"}'
```

Every successful action returns `assetPath`, `groups` (`name`, `path`,
`parentPath`) and `exposedParameters` (`name`, `guid`, `groupPath`, `parameter`).
Only group `Volume` can be exposed by this tool. Parameters exposed elsewhere
are also listed; their `groupPath` and `parameter` are null when they are not
group Volume parameters. Internal Unity audio editor APIs are isolated in the
bridge; unavailable APIs return `AUDIO_MIXER_API_ERROR`.

`manage_asset_import_settings` supports AudioImporter `modify` and `get`:
`loadType`, `compressionFormat`, `quality` (0–1), `forceToMono`,
`loadInBackground`, `ambisonic`, `sampleRateSetting`, and `sampleRateOverride`
(1–192000 Hz). Enum values use Unity's exact enum names. Settings target the
default sample settings; existing platform overrides remain independent.
All requested values are validated before assigning any importer settings,
then `SaveAndReimport` persists them.

```bash
unity-cli raw manage_asset_import_settings --json '{"action":"modify","assetPath":"Assets/Music.wav","settings":{"loadType":"Streaming","compressionFormat":"Vorbis","quality":0.7,"forceToMono":false,"loadInBackground":true}}'
unity-cli raw manage_asset_import_settings --json '{"action":"get","assetPath":"Assets/Music.wav"}'
```

## Local Runtime Tools (No Unity Connection Required)

These tools run locally in Rust without a TCP connection to Unity Editor. [Reference Cache](#reference-cache) tools also run locally.

- `read` — Read C# source files
- `search` — Search code by pattern
- `list_packages` — List installed packages
- `get_symbols` — Get symbols in a file
- `build_index` — Build code search index
- `update_index` — Update code search index
- `get_index_status` — Get code search index status
- `find_symbol` — Find symbol definitions
- `find_refs` — Find symbol references. Lines and UTF-16 code-unit columns start at 1. The snippet includes one surrounding line on each side by default (snippetContext 0–20).
- `rename_symbol` — Rename a C# symbol
- `replace_symbol_body` — Replace a C# symbol body
- `insert_before_symbol` — Insert C# source before a symbol
- `insert_after_symbol` — Insert C# source after a symbol
- `remove_symbol` — Remove a C# symbol
- `validate_text_edits` — Validate C# text edits
- `write_csharp_file` — Write a complete C# source file
- `create_csharp_file` — Create a new C# source file
- `apply_csharp_edits` — Apply structured C# source edits
- `create_class` — Create a C# class

## Schema Notes

- `load_scene`:
  - exactly one of `scenePath` / `sceneName` is required (`oneOf`)
- `delete_gameobject`:
  - at least one of `path` / `paths` is required (`anyOf`)
- `input_keyboard`:
  - one of `action` (single action) or `actions` (batch) is required (`anyOf`)
- Action-based tools:
  - action-specific required fields are enforced via schema variants (`oneOf`)
  - examples:
    - `manage_layers` action `add` requires `layerName`
    - `package_manager` action `search` requires `keyword`
    - `addressables_manage` action `move_entry` requires `targetGroupName`
    - `execute_menu_item` action `get_available_menus` does not require `menuPath`

Examples:

```bash
unity-cli tool schema load_scene --output json
unity-cli tool schema delete_gameobject --output json
unity-cli tool schema input_keyboard --output json
unity-cli tool schema package_manager --output json
```

## Reference Cache

The `unity-cli reference *` family provides a local read-only mirror of the
official [UnityCsReference](https://github.com/Unity-Technologies/UnityCsReference)
source. Use it when you need the canonical signature or internal
implementation of a Unity API. The cache lives under
`~/.unity/cache/UnityCsReference/<version>/` (override with
`UNITY_CLI_CACHE_ROOT`). License acceptance is mandatory before the first
fetch via `--accept-license` or `UNITY_CLI_ACCEPT_LICENSE=1`.

[Reference Cache tool reference](specs/tools/tools-reference-cache.md)

Typed CLI equivalents:

```bash
unity-cli reference fetch --accept-license
unity-cli reference status --output json
unity-cli reference find-symbol --name Animator --kind class
unity-cli reference grep "class Animator " --context 3
unity-cli reference view Runtime/Export/Animation/Animator.bindings.cs --start-line 100 --max-lines 60
unity-cli reference diff --from 2022.3.10f1 --to 2023.2.20f1 --symbol UnityEngine.Animator
unity-cli reference resolve-symbol-at Assets/Scripts/Player.cs --line 42 --column 18
unity-cli reference embed-build --version 2023.2.20f1
unity-cli reference embed-search --query "animator state callback" --version 2023.2.20f1
unity-cli reference clean --keep 1 --dry-run
```

See `.claude-plugin/plugins/unity-cli/skills/unity-csharp-reference/` for the
companion skill and the `reference -> navigate -> edit` workflow.

## Inspect the installed catalog

```bash
unity-cli --help
unity-cli tool list --host 127.0.0.1 --port 6400 --output json | jq -r '.data[].name'
unity-cli tool schema create_scene --output json
```

## v0.13–v0.15 executable examples

These examples are also discoverable in the domain skills: [runtime testing](.claude-plugin/plugins/unity-cli/skills/unity-playmode-testing/SKILL.md), [Editor jobs](.claude-plugin/plugins/unity-cli/skills/unity-editor-tools/SKILL.md), and [Timeline assets](.claude-plugin/plugins/unity-cli/skills/unity-asset-management/SKILL.md). Select the intended Editor with host/port or project-path first.

### Input simulation and InputAction notifications

Requires Input System enabled and a running Play session. Replace the asset path
with an existing input asset. Enable the intended action map in the game's runtime
code and observe its `performed`/`canceled` callback (for example, log a counter).
`get_input_actions_state` inspects asset maps/actions/bindings; it does **not** prove
that callbacks fired, and a PlayerInput runtime copy can differ from the asset.

```bash
unity-cli raw input_keyboard --json '{"key":"space","action":"press","holdSeconds":0.2}'
unity-cli raw input_gamepad --json '{"action":"button","button":"a","buttonAction":"press","holdSeconds":0.2}'
unity-cli raw input_mouse --json '{"action":"move","x":100,"y":200,"absolute":true}'
unity-cli raw input_touch --json '{"action":"tap","x":100,"y":200,"touchId":0}'
unity-cli raw create_input_sequence --json '{"sequence":[{"type":"keyboard","params":{"action":"press","key":"space","holdSeconds":0.1}},{"type":"mouse","params":{"action":"move","x":100,"y":200,"absolute":true}}],"delayBetween":80}'
unity-cli raw get_input_actions_state --json '{"assetPath":"Assets/Input/Player.inputactions","includeBindings":true}'
unity-cli raw read_console --json '{"count":20}'
```

Check the callback evidence after sending input. `holdSeconds` holds a press across
frames before release; sequence `delayBetween` is milliseconds. Device state alone
is not evidence of a gameplay notification. For gamepad sticks, x/y specify
individual processed axes; a diagonally processed Vector2 can differ.

In Play Mode with dynamic input updates (the default), keyboard, mouse and gamepad
changes are applied in the game's next input update. Game code that polls
`wasPressedThisFrame` / `wasReleasedThisFrame` in `Update()` sees each press and
release once, and action callbacks fire in that same update, so allow a frame before
reading the result. With fixed or manual update modes the change is applied
immediately: actions are notified, but polled press/release edges are not reported.

### Video and PNG sequences

Requires a graphics-enabled Editor with Recorder installed and a visible Game View.
Start one session, allow frames to render, inspect status, then stop before starting
another. `format` accepts `mp4`, `webm`, or `png_sequence` (run the same flow for each).

```bash
unity-cli raw capture_video_start --json '{"captureMode":"game","format":"png_sequence","width":320,"height":180,"fps":10,"maxDurationSec":0}'
unity-cli raw capture_video_status --json '{}'
unity-cli raw capture_video_stop --json '{}'
```

Check `isRecording` and the final `outputPath`. For PNG sequences it names the first
frame in a unique session directory; verify subsequent PNG files exist too.

### Tests with Domain Reload enabled

Domain Reload may remain enabled in Enter Play Mode Settings. Start tests from
Edit Mode; the bridge persists and recovers the result across the reload. Poll
status until complete, including results, and inspect passed/failed counts. A
temporary disconnect during reload is not a failed test; reconnect and query status
instead of submitting a duplicate test run.

```bash
unity-cli raw run_tests --json '{"testMode":"PlayMode"}'
unity-cli raw get_test_status --json '{"includeTestResults":true}'
```

### Method hot reload preview

Requires optional FastScriptReload 1.8.0, a supported macOS Editor, a compiled
baseline and Play Mode. Replace the path with an existing eligible script.
Disable Fast Script Reload's automatic and on-demand reload in its settings first;
the bridge rejects concurrent patchers rather than changing those preferences.
Inspect `supported` before beginning; do not report an unsupported preview as a pass.

```bash
unity-cli raw hot_reload_status --json '{}'
unity-cli raw hot_reload --json '{"action":"begin","path":"Assets/HotReloadProbe.cs"}'
unity-cli raw hot_reload --json '{"action":"recover"}'
```

`begin` returns `appliedRevision`; to apply complete candidate source and verify the
actual method change, follow the [Hot Reload Preview Loop](.claude-plugin/plugins/unity-cli/skills/unity-development-loop/references/development-loop-playbook.md#hot-reload-preview-loop).
`recover` stops Play and recompiles; poll `hot_reload_status` until idle. Preview
does not save source. Persist a verified edit through `unity-csharp-edit` afterwards.
If `begin` returns `HOT_RELOAD_BASELINE_UNPROVEN`, run `recover`, wait for idle,
then re-enter Play Mode and begin again against the freshly compiled baseline.

### Player build and scene bake jobs

Run from Edit Mode after compilation/import finishes. Save the target scene first.
The build target must already be active with its support module installed. Paths
refer to the Editor host; use a new/empty output parent outside the project assets.
Replace scene/output paths and the returned IDs below with values for your project.

```bash
unity-cli raw build_player --json '{"target":"StandaloneOSX","scenes":["Assets/Scenes/Generated/E2E/Level.unity"],"outputPath":"/private/tmp/unity-cli-skill-build/Player.app","development":true}'
unity-cli raw get_build_status --json '{"buildId":"<returned-build-id>"}'
unity-cli raw cancel_build --json '{"buildId":"<returned-build-id>"}'
unity-cli raw start_scene_bake --json '{"target":"navmesh-surface","scenePath":"Assets/Scenes/Generated/E2E/Level.unity","surfacePath":"/BakeSurface"}'
unity-cli raw get_scene_bake_status --json '{"jobId":"<returned-job-id>"}'
```

For Windows use `StandaloneWindows64` and an `.exe` output. Poll `get_build_status`
until `state` is `succeeded`, `failed`, `interrupted`, or `cancelled`; only `succeeded` is a pass.
`cancel_build` stops a queued build at once; a running build stops at Unity's next
build checkpoint (`cancelRequested: true`), so keep polling after cancelling.
Inspect the report, artifacts and `changedProjectSettings` on completion.
Output ancestors must not be symbolic links; on macOS use `/private/tmp`, not `/tmp`.

Bake targets are `lighting`, `navmesh-legacy`, `navmesh-surface`, and `occlusion`.
Load only the target scene and close prefab/asset previews before baking (a preview
scene also triggers `MULTIPLE_SCENES`). Use its saved path and contributing geometry.
Lighting needs lightmap static geometry and a baked light; occlusion needs occluder
geometry. `navmesh-surface` additionally needs AI Navigation and a NavMeshSurface at
`surfacePath`. Omit `surfacePath` for other targets. Poll `get_scene_bake_status`
until `status` is `succeeded` or `failed`, then check saved artifacts and verification.
An accepted start is not completion; never start duplicate jobs while polling.

### Timeline assets, tracks, clips and bindings

Requires Timeline installed, Edit Mode, and an existing writable parent folder.
Use a new asset path for creation, then inspect before subsequent edits.

```bash
unity-cli raw manage_timeline --json '{"action":"create_asset","assetPath":"Assets/Timelines/Intro.playable"}'
unity-cli raw manage_timeline --json '{"action":"create_track","assetPath":"Assets/Timelines/Intro.playable","trackName":"Movement","trackType":"AnimationTrack"}'
unity-cli raw get_timeline --json '{"assetPath":"Assets/Timelines/Intro.playable"}'
```

Use inspected stable `trackId` values (GUID:localID), not track names. Only top-level
AnimationTrack editing is supported. For `add_clip`, supply `animationClipPath`,
`start`, and positive `duration`; re-inspect before `update_clip`/`remove_clip` and
include `clipIndex` plus `expectedClip` from that snapshot. To bind or evaluate a
PlayableDirector, use full hierarchy paths for `directorPath`/`animatorPath`.
Inspect `unity-cli tool schema manage_timeline` for action-specific required fields.

## License

Keep the copyright and permission notices in the [MIT license](LICENSE) when redistributing.
We recommend crediting unity-cli in your application's README, credits or About
screen. See [ATTRIBUTION.md](ATTRIBUTION.md) for templates.
