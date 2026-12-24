## [0.22.0] - 2026-12-09

### Features

- *(lsp)* `write_csharp_file`, `create_csharp_file` and `apply_csharp_edits`
  now fill `changedSymbols`. The field was always `[]`, so a caller that
  trusted it concluded that no symbol had changed. It lists the name paths
  that were added, removed or changed, in the form `get_symbols` uses,
  previews included. A rewrite that changes only whitespace or comments
  reports no symbol, and a type is listed only when its own declaration
  changed ([#601](https://github.com/akiojin/unity-cli/issues/601),
  [#604](https://github.com/akiojin/unity-cli/pull/604)).
- *(release)* A release-candidate CLI can install its matching bridge. The
  CLI needs a bridge with exactly its own version, and OpenUPM carries only
  stable versions. A release candidate now reports its own version
  (`X.Y.Z-rc.N`), and `setup`, `bridge install` and `bridge upgrade` declare
  the bridge by Git URL at the tag of that release candidate. A stable CLI
  keeps the OpenUPM version, and `bridge upgrade` moves a release-candidate
  Git URL back to it. A release-candidate CLI is not replaced by auto-update
  ([#608](https://github.com/akiojin/unity-cli/issues/608),
  [#609](https://github.com/akiojin/unity-cli/pull/609)).

### 🐛 Bug Fixes

- *(lsp)* `waitForCompile` no longer fails with `compile_wait_failed`
  (`UNAUTHORIZED`) when the write causes a Domain Reload. The Bridge creates
  a new token for every Editor domain, and the read of the compilation state
  could be rejected although the write and the compilation had succeeded.
  That read is now retried within the existing 60 s limit; the write is not
  repeated. A structured error from Unity is also reported with its code and
  message instead of `UNKNOWN_ERROR`
  ([#600](https://github.com/akiojin/unity-cli/issues/600),
  [#607](https://github.com/akiojin/unity-cli/pull/607)).
- *(update)* A failed update check is no longer silent. `unity-cli` prints a
  warning to stderr and tries again after 10 minutes instead of 4 hours. A
  rate-limited GitHub API response says so, with the reset time and the
  `GITHUB_TOKEN` / `GH_TOKEN` hint. `cli doctor` and `daemon status` report
  `updateAvailable: null` when the latest release could not be checked
  ([#603](https://github.com/akiojin/unity-cli/issues/603),
  [#606](https://github.com/akiojin/unity-cli/pull/606)).

### 📚 Documentation

- *(install)* The manual install path and the copy-paste agent prompt now
  include the C# LSP step (`unity-cli lsp install`, `unity-cli lsp doctor`)
  and list the tools that need the LSP, in all seven READMEs
  ([#602](https://github.com/akiojin/unity-cli/issues/602),
  [#605](https://github.com/akiojin/unity-cli/pull/605)).
- *(release)* The READMEs and `RELEASE.md` describe how to install a release
  candidate together with its bridge
  ([#609](https://github.com/akiojin/unity-cli/pull/609)).

## [0.21.1] - 2026-12-08

### 🐛 Bug Fixes

- *(input)* A key pressed with `input_keyboard` and still held when Play Mode
  ended is now released. It used to be reported as held at the start of the
  next Play Mode session, and pressing it again had no effect. Holds started
  with `holdSeconds` that have not run out are dropped at the same time, so
  they no longer release a key or button in the next session
  ([#596](https://github.com/akiojin/unity-cli/issues/596),
  [#598](https://github.com/akiojin/unity-cli/pull/598)).

### 📚 Documentation

- *(development)* The local E2E guide says that input simulation needs the
  player loop to run (Run In Background, or a focused Editor)
  ([#598](https://github.com/akiojin/unity-cli/pull/598)).

## [0.21.0] - 2026-12-08

### Features

- *(cli)* Turn auto-update on or off in the Unity Editor: Project Settings >
  Unity CLI Bridge > **Auto-update unity-cli** (default on). The value is
  kept in EditorPrefs (key `UnityCli.Cli.AutoUpdate`), so it applies to every
  project on the computer and is not shared through version control.
  `unity-cli` reads it without a running Editor (registry on Windows,
  preferences domain on macOS, prefs file on Linux) and never writes it.
  `UNITY_CLI_NO_AUTO_UPDATE=1` still overrides the setting, and
  `unity-cli cli doctor` reports the effective value and its source as
  `autoUpdate` ([#593](https://github.com/akiojin/unity-cli/pull/593)).
- *(build)* Add `cancel_build`. A queued Player build is cancelled at once; a
  running build stops at Unity's next build callback and ends as `cancelled` /
  `BUILD_CANCELLED`. The command is answered while the build blocks the main
  thread ([#578](https://github.com/akiojin/unity-cli/issues/578),
  [#592](https://github.com/akiojin/unity-cli/pull/592)).

### 🐛 Bug Fixes

- *(bridge)* Package import/export, debounced asset refresh, video capture
  and the Fast Script Reload adapter no longer stall while the Editor is in
  the background. They used `EditorApplication.delayCall`, which is not
  pumped without focus; the bridge now schedules this work on
  `EditorApplication.update`
  ([#578](https://github.com/akiojin/unity-cli/issues/578),
  [#592](https://github.com/akiojin/unity-cli/pull/592)).

### 🧪 Testing

- *(runtime)* Verify the Development-only runtime bridge on Windows with Mono
  and IL2CPP (6000.0.85f2, 6000.3.30f1, 6000.6.12f1; release, Development and
  Development without the define): 18 of 18 builds behave as designed, with
  no product code change. Linux Build Support and Unity 2022.3 were not
  available on the host and remain unverified
  ([#581](https://github.com/akiojin/unity-cli/issues/581),
  [#591](https://github.com/akiojin/unity-cli/pull/591)).
- *(build)* The Player build E2E harness runs on Windows
  ([#592](https://github.com/akiojin/unity-cli/pull/592)).

### 📚 Documentation

- *(readme)* The install section starts with a one-line request to an agent
  ("Set up akiojin/unity-cli") and the steps the agent runs for it, in every
  README language ([#590](https://github.com/akiojin/unity-cli/pull/590)).

### ⚙️ Miscellaneous Tasks

- *(release)* Publish a GitHub prerelease `v<version>-rc.<n>` for every push
  to `develop`. Stable releases, crates.io, Homebrew and winget are unchanged
  ([#589](https://github.com/akiojin/unity-cli/pull/589)).

## [0.20.0] - 2026-12-07

### Behavior changes and migration

- *(input)* With dynamic input updates (the default), a simulated keyboard,
  mouse or gamepad change sent from the CLI during Play Mode is now applied in
  the player's next input update instead of inside the Editor tick that ran
  the command. `InputAction` callbacks therefore arrive with that update, and
  a change sent while the Editor is paused waits until the game resumes or
  steps a frame. Fixed and manual update modes, touch, Edit Mode and callers
  inside the player loop are unchanged
  ([#570](https://github.com/akiojin/unity-cli/issues/570),
  [#582](https://github.com/akiojin/unity-cli/pull/582)).
- *(runtime)* `UnityCliRuntime.AllowInNonDevelopmentBuilds` is `[Obsolete]`
  and has no effect: the runtime bridge can no longer be enabled in a
  non-Development build. The `UnityCliRuntime` type exists only in the Editor
  and in Development builds, so game code that sets `BindHost` / `Port` must
  be wrapped in `#if DEVELOPMENT_BUILD || UNITY_EDITOR`
  ([#581](https://github.com/akiojin/unity-cli/issues/581),
  [#583](https://github.com/akiojin/unity-cli/pull/583)).
- *(release)* The macOS arm64 binary now targets macOS 13.4 or later, matching
  the bundled ONNX Runtime; the Intel binary keeps 10.13
  ([#553](https://github.com/akiojin/unity-cli/issues/553),
  [#555](https://github.com/akiojin/unity-cli/pull/555)).

### Features

- *(runtime)* Call tools inside a built Player. Define `UNITY_CLI_RUNTIME` and
  make a Development Build: the Player starts a loopback, token-authenticated
  runtime bridge and writes a lock file under `~/.unity-cli/players/`.
  `--target editor|player` (or `UNITY_CLI_TARGET`) selects the endpoint, and
  the CLI and the MCP adapter share one Player tool catalog. Ten built-in
  Player tools are available (`ping`, `list_tools`, `get_logs`, `clear_logs`,
  `get_hierarchy`, `find_gameobject`, `get_gameobject_details`,
  `get_component_values`, `take_screenshot`, `quit_player`), plus project
  tools marked for the Player. `eval_csharp` is not available in a Player
  (`EVAL_NOT_SUPPORTED_IN_PLAYER`). A build stamp reports the bridge, project
  and Unity versions through `ping`. Without the define, nothing is included
  in the build. See `docs/design/runtime-player.md`
  ([#577](https://github.com/akiojin/unity-cli/issues/577),
  [#579](https://github.com/akiojin/unity-cli/pull/579)).
- *(package)* `package import` imports a local `.unitypackage` without a
  dialog, and `list_cached` / `import_cached` select an already downloaded
  Asset Store package by name or ID. The command waits for the import,
  compilation and domain reload, and returns the asset list and state as JSON
  ([#559](https://github.com/akiojin/unity-cli/issues/559),
  [#563](https://github.com/akiojin/unity-cli/pull/563)).
- *(package)* Semi-automatic Asset Store acquisition: `asset-store-open` opens
  My Assets, `asset-store-wait` waits for a package you download by hand to
  appear in the cache, and `asset-store-import` imports it. The Download click
  stays manual ([#565](https://github.com/akiojin/unity-cli/issues/565),
  [#566](https://github.com/akiojin/unity-cli/pull/566)).

### 🐛 Bug Fixes

- *(bridge)* `build_player` no longer stays `queued` forever on a background
  Editor, which left every later request rejected with `BUILD_BUSY`. An
  accepted build now starts from `EditorApplication.update`
  ([#578](https://github.com/akiojin/unity-cli/issues/578),
  [#580](https://github.com/akiojin/unity-cli/pull/580)).
- *(runtime)* Keep the runtime bridge out of non-Development builds: with
  `UNITY_CLI_RUNTIME` defined, a non-Development Player no longer contains
  `UnityCliBridge.RuntimeBridge.dll` or the build stamp
  ([#581](https://github.com/akiojin/unity-cli/issues/581),
  [#583](https://github.com/akiojin/unity-cli/pull/583)).
- *(input)* Simulated presses and releases are now visible to game code that
  polls `wasPressedThisFrame` / `wasReleasedThisFrame` in `Update()`
  ([#570](https://github.com/akiojin/unity-cli/issues/570),
  [#582](https://github.com/akiojin/unity-cli/pull/582)).
- *(input)* The virtual mouse, gamepad and touchscreen added for input
  simulation are removed when Play Mode ends and reused by name, so a second
  Play session no longer adds `UnityCliVirtualMouse1` and so on
  ([#584](https://github.com/akiojin/unity-cli/issues/584),
  [#585](https://github.com/akiojin/unity-cli/pull/585)).
- *(editor)* On Windows, `editor close` finds the local Editor's PID when the
  project path contains non-ASCII characters, and an accepted quit is
  performed after its response is sent, ahead of pending commands
  ([#545](https://github.com/akiojin/unity-cli/issues/545),
  [#550](https://github.com/akiojin/unity-cli/pull/550)).
- *(lsp)* On Windows, the background C# LSP installation starts without a
  console window, can be retried after a failure, and reports its state,
  failure reason and recovery command in `lsp doctor` (`autoInstall`)
  ([#547](https://github.com/akiojin/unity-cli/issues/547),
  [#561](https://github.com/akiojin/unity-cli/pull/561)).
- *(lspd)* On Windows, `lspd status` and `lsp doctor` show the port, OS error
  and recovery steps after a failed bind
  ([#549](https://github.com/akiojin/unity-cli/issues/549),
  [#556](https://github.com/akiojin/unity-cli/pull/556)).
- *(release)* Link the Apple Silicon ONNX Runtime with compiler-rt, which
  restores the `aarch64-apple-darwin` release build
  ([#553](https://github.com/akiojin/unity-cli/issues/553),
  [#555](https://github.com/akiojin/unity-cli/pull/555)).

### 🧪 Testing

- *(perf)* The real Editor performance gate now also runs on Windows, with
  its own budgets (`editor_windows_*`, `editor_eval_windows`) measured on
  Unity 6000.3.30f1 and 6000.6.12f1. The macOS budgets are unchanged.
- *(bridge)* CI fails when the obsolete instance ID APIs are reintroduced in
  the Bridge ([#546](https://github.com/akiojin/unity-cli/issues/546),
  [#554](https://github.com/akiojin/unity-cli/pull/554)).
- *(lspd)* Cover listener survival after a real TCP reset (Windows 10054)
  ([#549](https://github.com/akiojin/unity-cli/issues/549),
  [#557](https://github.com/akiojin/unity-cli/pull/557)).
- *(runtime)* Add EditMode tests for `RuntimeToolRegistry` and the build
  stamp ([#580](https://github.com/akiojin/unity-cli/pull/580),
  [#583](https://github.com/akiojin/unity-cli/pull/583)).

### 📚 Documentation

- *(skills)* Complete the first-time setup, prerequisite package and
  CI / Docker / WSL2 guidance in the distributed skills
  ([#548](https://github.com/akiojin/unity-cli/issues/548),
  [#558](https://github.com/akiojin/unity-cli/pull/558)).
- *(readme)* Sync the skill and tool counts, the configuration guide and the
  six translations, and document `cargo install unity-cli`
  ([#571](https://github.com/akiojin/unity-cli/issues/571),
  [#572](https://github.com/akiojin/unity-cli/pull/572)).
- *(package)* Record why downloading new Asset Store packages from the CLI is
  not supported ([#560](https://github.com/akiojin/unity-cli/issues/560),
  [#564](https://github.com/akiojin/unity-cli/pull/564)).
- *(lsp)* Reconcile the Windows daemon reset regression evidence
  ([#562](https://github.com/akiojin/unity-cli/pull/562)).

### ⚙️ Miscellaneous Tasks

- *(deps)* Update cargo (toml_edit, ureq, fastembed, clap, regex) and npm
  development dependencies
  ([#568](https://github.com/akiojin/unity-cli/pull/568),
  [#569](https://github.com/akiojin/unity-cli/pull/569),
  [#573](https://github.com/akiojin/unity-cli/pull/573),
  [#574](https://github.com/akiojin/unity-cli/pull/574),
  [#576](https://github.com/akiojin/unity-cli/pull/576)).

### Acknowledgements

- Thanks to @arghhhhh for reporting
  [#570](https://github.com/akiojin/unity-cli/issues/570).

## [0.19.1] - 2026-11-10

### 🐛 Bug Fixes

- *(bridge)* Fix the CS0619 compile errors in `PrefabWorkflowHandler` on
  Unity 6000.5 and newer (including Unity 7.0 Alpha), where the obsolete
  `GetInstanceID()` / `EditorUtility.InstanceIDToObject` APIs are errors. Prefab
  override listing and apply/revert now resolve object identities through the
  version-aware `ObjectIdentity` helper
  ([#546](https://github.com/akiojin/unity-cli/issues/546),
  [#551](https://github.com/akiojin/unity-cli/pull/551)).
- *(lsp)* `create_class` once again writes the generated `.cs` file directly
  when `UNITY_CLI_LSP_MODE=off`, restoring the v0.18.1 behavior. Other modes
  keep the LSP write path and its result fields; other C# write tools still
  require the LSP ([#531](https://github.com/akiojin/unity-cli/issues/531),
  [#532](https://github.com/akiojin/unity-cli/pull/532)).
- *(transport)* When `UNITY_CLI_AUTH_TOKEN_FILE` is set, wait (within the
  request timeout) for that same token file to reappear during a reload
  instead of failing or falling back to another token
  ([#551](https://github.com/akiojin/unity-cli/pull/551)).
- *(lspd)* Keep the LSP daemon listening after a single client connection
  fails ([#551](https://github.com/akiojin/unity-cli/pull/551)).
- *(deps)* Bump quinn-proto to 0.11.19 and rustls to 0.23.46
  ([#529](https://github.com/akiojin/unity-cli/issues/529),
  [#530](https://github.com/akiojin/unity-cli/pull/530)).

### 🧪 Compatibility

- *(compat)* Verify Unity 7.0 Alpha 7000.0.0a16 (CoreCLR Editor), 6000.6.8f1
  and 6000.3.28f1 on Windows 11: Bridge compilation, baseline suites and the
  all-tools sweep pass on all three Editors. The Windows E2E runner isolates
  the Editor registry, tools directory and daemon ports of each run
  ([#544](https://github.com/akiojin/unity-cli/issues/544),
  [#551](https://github.com/akiojin/unity-cli/pull/551)).
- *(windows)* Add `UNITY_CLI_UNITYD_PORT` (default `6422`) and
  `UNITY_CLI_LSPD_PORT` (default `6421`) to choose the Windows loopback daemon
  ports ([#551](https://github.com/akiojin/unity-cli/pull/551)).

### 📚 Documentation

- *(windows)* Record the current Windows setup and discovery evidence
  ([#533](https://github.com/akiojin/unity-cli/pull/533), for
  [#470](https://github.com/akiojin/unity-cli/issues/470)).
- *(comparison)* Publish the October comparison investigation
  ([#538](https://github.com/akiojin/unity-cli/pull/538)).

### ⚙️ Miscellaneous Tasks

- *(deps)* Update cargo (tokio, ureq, fastembed, libc, similar, zip,
  toml_edit) and npm development dependencies
  ([#535](https://github.com/akiojin/unity-cli/pull/535),
  [#536](https://github.com/akiojin/unity-cli/pull/536),
  [#539](https://github.com/akiojin/unity-cli/pull/539),
  [#540](https://github.com/akiojin/unity-cli/pull/540),
  [#542](https://github.com/akiojin/unity-cli/pull/542),
  [#543](https://github.com/akiojin/unity-cli/pull/543)).

## [0.19.0] - 2026-10-19

### Breaking changes and migration

- `create_class` now writes through the C# LSP write path (the same path as
  `create_csharp_file`) instead of writing the file directly
  ([#493](https://github.com/akiojin/unity-cli/pull/493)). With
  `UNITY_CLI_LSP_MODE=off` it now fails with a "requires LSP" error and writes
  nothing; in v0.18.1 it wrote the file silently. Arguments are unchanged, and
  the output keeps `success` / `path` / `content` and adds the LSP result fields
  (`applied`, `changedFiles`, `diagnostics`, `backend`).
  Migration: remove `UNITY_CLI_LSP_MODE=off` (or set it to `auto` /
  `required`) and install the LSP with `unity-cli lsp install`. Automation that
  must run without the LSP should write the `.cs` file itself, then run
  `unity-cli raw refresh_assets` and check `get_compilation_state`.

### Features

- *(lsp)* Make LSP the default backend for C# symbol search
  (`get_symbols` / `find_symbol` / `find_refs` / `build_index`). An unset
  `UNITY_CLI_LSP_MODE` now means `auto`: the LSP is used when available, and the
  local index is used otherwise, with `backend: "index"` and a `fallbackReason`
  (`lsp_not_installed`, `lsp_unavailable`, `lsp_timeout`, `lsp_disabled`).
  `UNITY_CLI_LSP_AUTO_TIMEOUT_MS` (default 10000) sets the fallback timeout. A
  missing LSP is installed in the background
  ([#495](https://github.com/akiojin/unity-cli/pull/495)).
- *(scripts)* Add `scripts/install-from-source.sh` / `.ps1` to install a source
  build as the managed binary ([#481](https://github.com/akiojin/unity-cli/pull/481)).
- *(skills)* Route C# script creation and compile-error fixes through the LSP
  write tools, with a documented fallback when the LSP write path fails
  ([#493](https://github.com/akiojin/unity-cli/pull/493),
  [#496](https://github.com/akiojin/unity-cli/pull/496)).

### 🐛 Bug Fixes

- *(lsp)* Keep the original BOM (UTF-8, UTF-16 LE/BE, UTF-32 LE/BE) and newline
  convention (LF, CRLF, lone CR) when the C# LSP write tools save a file
  ([#507](https://github.com/akiojin/unity-cli/pull/507),
  [#513](https://github.com/akiojin/unity-cli/pull/513)).
- *(lsp)* Normalize a lone CR in edits to the file's newline style in LF and
  CRLF files, while keeping CRs that are part of string values, including in
  inactive and malformed preprocessor branches
  ([#517](https://github.com/akiojin/unity-cli/pull/517),
  [#518](https://github.com/akiojin/unity-cli/pull/518),
  [#519](https://github.com/akiojin/unity-cli/pull/519),
  [#521](https://github.com/akiojin/unity-cli/pull/521)).
- *(lsp)* Keep trailing comments when `replace_symbol_body` replaces a method
  body ([#503](https://github.com/akiojin/unity-cli/pull/503)).
- *(lsp)* Add `using UnityEngine;` to ScriptableObject classes from
  `create_class` ([#502](https://github.com/akiojin/unity-cli/pull/502)).
- *(lsp)* Resolve canonical file URIs across Windows and Unix, so Assets symbol
  search works with `file:///C:/...` roots
  ([#512](https://github.com/akiojin/unity-cli/pull/512)).
- *(lsp)* Wait for a live auto-started lspd (up to
  `UNITY_CLI_LSPD_START_TIMEOUT_MS`, default 60000) instead of failing after
  5 seconds, log lspd stderr to `lspd.log`, and bound Windows cold-start TCP
  connection waits ([#505](https://github.com/akiojin/unity-cli/pull/505),
  [#506](https://github.com/akiojin/unity-cli/pull/506)).
- *(update)* Keep the installed CLI on `unityd start` / `lspd` when
  `UNITY_CLI_NO_AUTO_UPDATE=1` ([#479](https://github.com/akiojin/unity-cli/pull/479)).
- *(install)* Retry transient download errors in `install.sh` / `install.ps1`
  ([#515](https://github.com/akiojin/unity-cli/pull/515)).
- *(windows)* Harden Editor launches, `\\?\` path handling, MCP profile
  isolation, reference fetch and bake validation on Windows
  ([#471](https://github.com/akiojin/unity-cli/pull/471)).

### 🧪 Testing

- *(lsp)* Measure C# write reliability on macOS, Linux and Windows
  ([#497](https://github.com/akiojin/unity-cli/pull/497),
  [#508](https://github.com/akiojin/unity-cli/pull/508),
  [#510](https://github.com/akiojin/unity-cli/pull/510)).
- *(ci)* Check the published install on Windows, Wayland `grim` screenshots and
  the global skills install ([#466](https://github.com/akiojin/unity-cli/pull/466)).

### 📚 Documentation

- *(readme)* Split install instructions into an LLM-agent prompt and a manual
  path; the prompt also updates the CLI and the Unity bridge
  ([#485](https://github.com/akiojin/unity-cli/pull/485),
  [#489](https://github.com/akiojin/unity-cli/pull/489)).
- *(skills)* Document per-tool GameObject parameter names
  ([#478](https://github.com/akiojin/unity-cli/pull/478)).

### ⚙️ Miscellaneous Tasks

- *(ci)* Auto-merge reviewed external PRs pinned to the labeled head SHA
  ([#492](https://github.com/akiojin/unity-cli/pull/492)); make the Codecov
  upload non-fatal ([#473](https://github.com/akiojin/unity-cli/pull/473)).
- *(deps)* Update cargo, npm and GitHub Actions dependencies, keeping bincode 1
  so existing embedding indexes still load, and move to zip 9 for reference
  archive extraction
  ([#467](https://github.com/akiojin/unity-cli/pull/467),
  [#469](https://github.com/akiojin/unity-cli/pull/469),
  [#476](https://github.com/akiojin/unity-cli/pull/476),
  [#482](https://github.com/akiojin/unity-cli/pull/482),
  [#483](https://github.com/akiojin/unity-cli/pull/483),
  [#524](https://github.com/akiojin/unity-cli/pull/524),
  [#526](https://github.com/akiojin/unity-cli/pull/526), for
  [#525](https://github.com/akiojin/unity-cli/issues/525)).

### Acknowledgements

- Thanks to @arghhhhh for
  [#478](https://github.com/akiojin/unity-cli/pull/478),
  [#479](https://github.com/akiojin/unity-cli/pull/479) and
  [#481](https://github.com/akiojin/unity-cli/pull/481).

## [0.18.1] - 2026-10-03

### 📦 Distribution

- Enable Homebrew tap publishing. Starting with this release the release workflow
  pushes `Formula/unity-cli.rb` to
  [akiojin/homebrew-tap](https://github.com/akiojin/homebrew-tap), so
  `brew install akiojin/tap/unity-cli` installs unity-cli on macOS and Linux.

### 🐛 Bug Fixes

Windows-only defects found by the new Windows CI job
([#460](https://github.com/akiojin/unity-cli/pull/460)):

- *(reference)* Store reference index paths with `/` so `reference diff --path`
  matches on Windows.
- *(tooling)* Reject rooted and drive-prefixed paths (`/etc/passwd`, `C:file`)
  in project-relative resolution; on Windows they are not absolute but still
  replaced the project root.
- *(discovery)* Treat PID 0 (System Idle Process) as not running, so a stale
  Editor lockfile is no longer reported as alive.
- *(screenshot)* Drop the `\\?\` verbatim prefix before the OS capture
  fallback saves the image; with `--project-path` or `UNITY_PROJECT_ROOT` the
  fallback previously wrote no file.

### 🧪 Testing

- *(ci)* Run `cargo test` on Windows and add Editor-less Windows and Linux
  platform checks (lockfile discovery, `setup --dry-run`, OS screenshot
  fallback, `install.ps1`).

### 📚 Documentation

- *(changelog)* Credit @jewer3330 for the #236 proposal in v0.18.0

## [0.18.0] - 2026-10-02

### Breaking changes and migration

- `--output json` now emits `{success, command, data, errors, warnings}` for
  success and failure. Read existing tool fields through `.data` (for example,
  `jq '.data'` or `json.loads(stdout)["data"]`), check the process exit status
  and `success`, and inspect `errors[].code`. Diagnostics remain on stderr;
  `--help` and `--version` retain their normal informational output.
- Update automation that assumes every failure exits with code 1. The stable
  codes are 0 success, 1 general failure, 2 invalid arguments, 3 authentication
  failure, 4 unmet precondition, 6 operation failure/timeout, 7 Editor unreachable,
  and 8 completed test failure (130/143 for signal termination). A timeout does
  not prove a mutation did not run: inspect the request/job status before retrying.
  See the [result contract](docs/tools.md#json-results-and-exit-codes).
- TCP requests, including ping and eval, now require the current Editor's
  authentication token, and the default bind address is loopback. Upgrade the CLI
  and Bridge together; CLI/unityd read the private discovery lockfile automatically.
  Custom TCP clients must send its `authToken` on every request and reload it
  after domain reload. For remote clients, mount the lockfile directory and set
  `UNITY_CLI_AUTH_TOKEN_FILE` to the Editor lockfile; restart existing daemons after
  changing credential settings. Explicitly configure non-loopback binding when
  remote access is required. See [authentication setup](docs/configuration.md#authentication)
  and the temporary legacy-client opt-out below.

- Together with the JSON envelope migration, `tool list --output json`
  now returns schema-bearing objects in `data`, with `name`, `description`,
  `params_schema` and `source: builtin|custom` (plus execution/result metadata).
  Change name extraction from `.data[]` to `.data[].name`, or add
  `--names-only` to retain the name array. Pre-envelope consumers must also
  unwrap `data`. `--compact` retains `{name, description}`; plain text still
  prints names. `tool schema` includes the same source metadata.

### Features

- Manage Editor lifecycle with project-aware discovery, safe startup, and shutdown
  commands.
- Connect MCP clients through the thin stdio adapter and configure them with
  `mcp configure`; reuse the CLI's dynamic tool discovery and authentication.
- Run tests in an existing or headless Editor and export NUnit/JUnit reports,
  with stable failure exit codes for CI.
- Register project-local Editor tools with public static methods marked
  `[UnityCliBridge.Tools.UnityCliTool("name")]` and optional `[UnityCliArg]`
  parameter descriptions. Discover them after recompilation via `list_tools`,
  `tool list` and `tool schema`; call them with `raw` without rebuilding the CLI.
- Validate custom parameters before execution, reject builtin/duplicate names,
  execute on the main thread, and return structured errors for user exceptions.
  See [custom tool authoring and migration](docs/tools.md#extending-with-project-local-tools).

### Security

- Require per-Editor authentication for TCP Bridge requests, including ping and
  C# eval. Store a random 256-bit token in the discovery lockfile with POSIX 0600
  permissions. CLI and unityd read it automatically; remote clients can use
  `UNITY_CLI_AUTH_TOKEN_FILE` with a mounted lockfile.
- Default the Bridge bind address to loopback, including failed settings loads,
  and warn in the Editor Console for non-loopback listeners.
- For this release only, `UNITY_CLI_ALLOW_UNAUTHENTICATED=1` in the Editor
  environment permits legacy clients without a token. The CLI emits a stderr
  deprecation warning when set. This opt-out will be removed in the next minor
  release, when authentication becomes mandatory without exception.

### Bug fixes

- Keep unityd running when a client connection is malformed or disconnected.
- Avoid inheriting the caller's stdout pipe when starting unityd on Windows.
- Make Addressables optional in the Bridge package.
- Preserve offline builtin discovery when project-local tools are unavailable.

### Documentation

- Publish the official Unity CLI comparison and measured latency benchmarks.
- Document the Development Player connection design. Runtime Player connectivity
  is not implemented by this release.

### Acknowledgements

- Thanks to @jewer3330, whose pull request
  [#236](https://github.com/akiojin/unity-cli/pull/236) proposed a built-in MCP
  stdio server (`unity-cli mcp`) and project-side custom tool registration
  through C# attributes ahead of this release. v0.18.0 delivers the same
  direction as separate implementations: the MCP stdio adapter
  ([#454](https://github.com/akiojin/unity-cli/pull/454)) and `[UnityCliTool]`
  project-local tools ([#453](https://github.com/akiojin/unity-cli/pull/453)).
  #236 itself was not merged.

## [0.17.0] - 2026-10-01

### 🚀 Features

- *(perf)* Add CLI and Editor latency regression harnesses
- *(prefab)* Add override management and unpack tools
- *(skills)* Add new Unity project bootstrap workflow
- *(skills)* Install and refresh embedded skills for four clients
- *(skills)* Add URP setup and Bloom visual workflow
- *(skills)* Add verified UPM package management workflow
- *(skills)* Add verified UI Toolkit build workflow
- *(audio)* Add mixer authoring and AudioImporter settings
- *(skills)* Add 2d sprite tilemap workflow
- *(skills)* Add verified audio setup workflow
- *(skills)* Add verified localization workflow

### 🐛 Bug Fixes

- *(perf)* Discard disturbed focus cycles and strengthen measurements
- *(perf)* Retain results when Editor measurement is interrupted
- *(perf)* Isolate Game View focus and regenerate URP upgrade cache
- *(perf)* Distinguish screenshot activation from focus interference
- *(skills)* Bootstrap missing CLI before scene creation
- *(setup)* Return a side-effect-free dry-run plan
- *(skills)* Include canonical tool schemas in routing catalog
- *(skills)* Preserve UPM workflow routing and finalize evidence
- *(cli)* Await C# post-write compilation on the selected endpoint
- *(console)* Align severity flags and full console counts
- *(capture)* Include UI in final Game screenshots

### 📚 Documentation

- *(skills)* Expose v0.13-v0.15 tool workflows
- *(perf)* Record passing Editor and transport gate evidence
- *(skills)* Require Editor tools for serialized asset edits
- *(skills)* Record URP integration verification for issue 427

### 🧪 Testing

- *(e2e)* Extend Editor compatibility matrix
- *(perf)* Establish Editor budgets from four measured conditions
- *(perf)* Calibrate background median budgets for update jitter
- *(rust)* Isolate daemon-dependent tests from home runtime
- *(skills)* Retain UI Toolkit operation logs

### ⚙️ Miscellaneous Tasks

- *(work)* Record v0.16.0 release completion
- *(work)* Record performance gate pull request
- Merge develop and preserve both skill routing suites
- *(work)* Record skills distribution pull request
- Merge develop and preserve dry-run update guards
- Merge develop and preserve both skill workflows
- Merge develop for URP skill integration
- Resync PR #429 head
- *(skills)* Merge develop and preserve 2d and urp routing
- *(work)* Record pr 433 delivery
- *(work)* Record issue 381 acceptance audit
- *(skills)* Merge develop for localization delivery
- Merge develop preserving audio and localization skills
- *(work)* Record v0.17.0 release verification

## [0.16.0] - 2026-09-30

### 🚀 Features

- *(diagnostics)* Add unity-cli doctor for unreachable-bridge diagnosis
- *(tool)* Add query/category/compact/limit/offset filters to tool list
- *(capture)* Fall back to an OS screenshot when the Editor does not respond
- *(setup)* Add unity-cli setup and bridge install/upgrade/status (#363)
- *(connection)* Discover Editors via lockfiles and target them by project path
- *(dist)* Add Intel macOS CLI and LSP binaries and a PowerShell installer
- *(dist)* Verify installer and self-update downloads against SHA256SUMS
- *(dist)* Add Homebrew formula and winget publication jobs, enabled when their credentials are configured

### 🐛 Bug Fixes

- *(bridge)* Declare com.unity.ugui so projects without uGUI compile
- *(unityd)* Reconnect pooled Unity connections closed by an Editor restart
- *(setup)* Avoid the Input System restart dialog when installing the bridge (#363)
- *(hot-reload)* Replace methods for real on macOS ARM64 and x64 Editors

### 📚 Documentation

- *(hot-reload)* Record real Editor evidence for issue 390
- *(eval)* Record the isolated-HOME test run for #391

### ⚡ Performance

- *(eval)* Cache compilation references and compiled snippets

### ⚙️ Miscellaneous Tasks

- *(work)* Record issue 396 release scope

## [0.15.3] - 2026-09-30

### ⚡ Performance

- *(cli)* Default the Unity host to the 127.0.0.1 loopback literal

### ⚙️ Miscellaneous Tasks

- *(work)* Record issue 358 release start

## [0.15.2] - 2026-09-29

### 🧪 Testing

- *(bridge)* Run async tests on Unity 2022.3 test framework
- *(bridge)* Make collector tests pass on Unity 2022.3 test framework
- *(vfx)* Select VFX NUnit fixtures per installed VFX Graph package

### ⚙️ Miscellaneous Tasks

- *(work)* Record issue 354 release start

## [0.15.1] - 2026-09-29

### 🐛 Bug Fixes

- *(bridge)* Resolve animationRoot without APIs removed in Unity 6000.7

### ⚙️ Miscellaneous Tasks

- *(work)* Record issue 349 release start

## [0.15.0] - 2026-09-29

### 🚀 Features

- *(compat)* Verify all installed Unity Editors and close VFX version gaps
- *(animation)* Add numeric curve editing and Unity E2E

### 🐛 Bug Fixes

- *(e2e)* Cover tool catalog and stabilize daemon responses
- *(animation)* Integrate curve tools with current develop catalog
- *(animation)* Preserve dedicated e2e coverage after develop sync

### ⚙️ Miscellaneous Tasks

- *(work)* Record issue 339 verification handoff
- *(work)* Record issue 346 release start

## [0.14.1] - 2026-09-29

### 🚀 Features

- Add verified Play Mode hot reload previews
- *(reference)* Resolve published Unity source refs and track provenance
- Add verified scene baking jobs
- *(build)* Add player builds and structured reports

### 🐛 Bug Fixes

- Clear preview revision while verifying native patches
- *(build)* Reconcile tool catalog count with Timeline tools
- *(build)* Integrate player builds with current develop
- *(build)* Preserve player tools alongside vfx and hot reload
- *(input)* Integrate elapsed-time holds with editor notifications
- *(test)* Recover PlayMode results across domain reload
- *(input)* Preserve action types on latest develop
- *(bridge)* Use compatible object IDs in VFX handlers

### 🧪 Testing

- Observe pending hot reload inside the Editor
- *(build)* Compare complete CLI build reports
- *(build)* Retry E2E refresh while restarted Editor compiles
- *(instances)* Isolate runner instances test registry

### ⚙️ Miscellaneous Tasks

- *(work)* Record hot reload PR handoff
- *(hot-reload)* Integrate previews with current develop
- *(work)* Record hot reload integration verification
- *(hot-reload)* Preserve VFX tools during develop integration
- *(work)* Record issue 254 pull request handoff
- *(reference)* Integrate published source resolution with develop
- *(work)* Record scene baking PR
- Integrate verified scene baking with develop
- *(work)* Record player build replacement PR handoff
- *(work)* Record player build replacement verification
- *(work)* Finalize player build replacement handoff
- Preserve baking alongside player builds and hot reload
- Preserve reference checks alongside player and bake tools
- *(work)* Record issue 318 integration
- *(work)* Finalize issue 318 integration record

## [0.14.0] - 2026-09-29

### 🚀 Features

- *(editor)* Evaluate C# snippets in memory with structured results
- Automatically start unityd for remote operations
- *(vfx)* Add first-class Visual Effect Graph authoring commands
- *(vfx)* Add set_block_setting op and block settings in describe
- *(vfx)* Add add_context op and flow links in describe
- *(vfx)* Add add_operator and link_slots ops with operator/slot oracle
- *(vfx)* Add add_parameter op and parameters in describe
- *(vfx)* Add vfx_runtime tool for VisualEffect public-API control
- *(vfx)* Add link_flow op and context settings for Events breadth (#6)
- *(vfx)* Add set_bounds op + slot-value oracle
- *(vfx)* Add add_sticky_note op + describe oracle
- *(vfx)* Add set_instancing op + describe oracle
- *(vfx)* Prove Custom HLSL via existing primitives + relax oracle
- *(vfx)* Add Block subgraph multi-asset wiring
- *(vfx)* Prove Systems breadth via add_context chain + dataInstanceId oracle
- *(vfx)* Add Templates breadth — list + create_from_template
- *(vfx)* Add vfx_settings tool for VFX project settings
- *(vfx)* Extend vfx_settings with scope:preferences for VFX EditorPrefs
- *(vfx)* Prove Attributes (#7) via existing primitives — Pass-1 complete
- *(vfx)* Add set_slot_value op — write constants into input slots (#5)
- *(vfx)* Add unlink_slots op — break slot connections (#5)
- *(vfx)* Add set_operator_setting op + operator settings oracle (#4)
- *(vfx)* Add remove_* family — delete blocks/operators/parameters/contexts (#1/#2/#4/#9)
- *(vfx)* Add set_context_setting op — Spawn/Update/Output + Init data settings (#2)
- *(vfx)* Complete Blackboard parameter type matrix + constant + min/max (#9)
- *(vfx)* Add update_sticky_note + remove_sticky_note ops (#10)
- *(vfx)* Add set_block_enabled + reorder_block + move_block ops (#1)
- *(vfx)* Expose allowShaderExternalization preference (#13)
- *(vfx)* Add delete_system op + simulation space setting (#3)
- *(vfx)* Add add_custom_attribute op + attribute depth proofs (#7)
- *(vfx)* Close Custom HLSL — external ShaderInclude + function selector (#15)
- *(vfx)* Events depth — GPU events, payloads, Output Event, Initial Event Name (#6)
- *(vfx)* Operator cascaded inputs + operand type (#4)
- *(vfx)* Blackboard management — rename/category/reorder/duplicate params (#9)
- *(vfx)* Unlink_flow op + per-mode value slot proof (#2)
- *(vfx)* Per-instance initialEventName runtime override (vfx_runtime)
- *(vfx)* Runtime set_texture (Object-typed exposed property) + get_state oracle
- *(vfx)* Runtime set_mesh (Object-typed exposed Mesh property) + get_state oracle
- *(vfx)* Send_event attributes payload propagation, PlayMode-verified (#6 runtime tail)
- *(vfx)* Instancing multi-instance render + 3-gate reconciliation (#16 runtime tail)
- *(vfx)* Set_slot_value supports Object-typed slots by asset path (#5 full type coverage)
- *(vfx)* Link_slots/unlink_slots descend into descriptor-named child sub-slots (#5)
- *(vfx)* Inline<->property node conversion (convert_to_property / convert_to_inline) (#5)
- *(vfx)* Curve/gradient slot values + gradient describe oracle (#5 niche)
- *(vfx)* Set_slot_space — spaceable slot coordinate space (World/Local/None) finishes #5
- *(vfx)* Duplicate_block / duplicate_operator — clone blocks & operators (#1/#4)
- *(vfx)* Set_system_name op + systemName describe oracle (#3)
- *(vfx)* System (.vfx) subgraph create + reference (#8)
- *(vfx)* Operator subgraph define-outputs via add_parameter isOutput (#8)
- *(vfx)* Assign shaderGraph asset to composed Shader Graph output (#2)
- *(vfx)* Reorder_sticky_note (#10)
- *(vfx)* Insert_template — merge a template into an existing graph (#11)
- *(vfx)* Vfx_settings surfaces + sets VFXManager Object-ref fields (#12)
- *(vfx)* Link-driven block activation via activation:true endpoint (#1)
- *(vfx)* Rename + reorder cascaded operator inputs (#4)
- *(vfx)* Reorder_category for blackboard category order (#9)
- *(vfx)* Designate_template marks a .vfx as a custom template (#11)
- *(vfx)* Vfx_bake_sdf — bake a Mesh into an SDF Texture3D asset (#17)
- *(vfx)* Address block ops by contextIndex to disambiguate same-typed contexts
- *(vfx)* Vfx_runtime simulate op + runtime (live-component) eval tier
- *(vfx)* Canvas node positioning — position on add ops, move_node, describe oracle
- *(vfx)* Group_nodes op + describe groups oracle; move_node seeds parameter nodes
- *(vfx)* Compile feedback, scoped auto_layout, HLSL guard, skill restructure
- *(vfx)* Calibrate auto_layout spacing and parameter splitting; notes and groups survive layout
- *(vfx)* New nodes always take free canvas space
- *(vfx)* Node-level auto_layout default, framed placement, group notes
- *(vfx)* Defer-compile batching and describe-graph filtering
- *(vfx)* Integrate six VFX Graph tools with safe validation

### 🐛 Bug Fixes

- *(input)* Match requested processed gamepad stick axes
- *(input)* Persist input action edits to source json
- *(capture)* Honor video formats and validate recorded output
- *(tests)* Exclude suites from test result counts
- *(input)* Advance touch gestures across game frames
- *(ci)* Satisfy clippy question_mark lint
- *(reference)* Honor explicit branch for unknown Unity versions
- *(input)* Deliver action notifications from editor updates
- *(ci)* Satisfy current clippy question-mark lint
- *(bridge)* Preserve object IDs across Unity versions
- *(skills)* Gate unix-only symlink test for cross-platform builds
- Clippy question_mark in skills discover_root; refresh vfx_apply op list
- *(vfx)* Surface compound sub-slot links in describe oracle
- *(vfx)* Validate arguments before loading the graph and fail quietly

### 🚜 Refactor

- *(vfx)* Return { error } from handlers to match bridge convention

### 📚 Documentation

- *(agents)* Align agent instructions with current workflows
- *(input)* Record persistence verification evidence
- *(vfx)* Correct instancingMode enum in skill (Auto/Custom/Disabled, not ForceOn)
- *(skill)* Teach unity-vfx-graph the two new throughput flags

### 🧪 Testing

- *(input)* Verify processed stick axes through Unity batch host
- *(lsp)* Wait for complete mock daemon requests
- *(vfx)* Add VFX Graph to test project and behavioral handler tests
- *(vfx)* Tighten Custom HLSL breadth proof + add Tier-2 error oracle
- *(vfx)* Prove Operator subgraph reference end-to-end (#8)
- *(vfx)* Add Tier-2 error-oracle negative control
- *(vfx)* PlayMode runtime verification harness (live VisualEffect rig)
- *(vfx)* Output Event CPU callback PlayMode-verified (#6 runtime tail)
- *(vfx)* Particle-strip system compose-proof (#3)
- *(vfx)* Mesh-output + static-mesh system compose-proof (#3)
- *(vfx)* Cross-system spawning compose-proof (#3)
- *(vfx)* Subgraph exposed-input surfaces as parent input slot (#8)
- *(vfx)* Block subgraph Suitable Contexts via set_context_setting (#8)
- *(vfx)* Output flipbook size + blend + motion vectors (#2)
- *(vfx)* Custom HLSL buffer/texture types + multi-file include (#15)
- *(vfx)* Agent-mode eval harness (outcome + routing layers)
- *(vfx)* Expand agent eval to 15 tasks + fix flipbook uvMode doc bug
- *(vfx)* Eval coverage for particle-strip + mesh-output systems (17 tasks)

### ⚙️ Miscellaneous Tasks

- *(auto-merge)* Limit develop auto-merge to akiojin and dependabot PRs
- *(work)* Record issue 305 pull request
- *(input)* Keep develop skill discovery and drop issue-246 work records
- *(work)* Record issue 295 work events
- *(work)* Record issue-293 work events
- *(work)* Record issue 290 pull request
- *(work)* Record issue 251 pull request
- *(work)* Record issue 289 work events
- Merge develop Timeline support with editor eval
- *(work)* Record issue 253 pull request handoff
- *(work)* Record issue 252 pull request handoff
- *(vfx)* Lock VFX Graph 17.4.0 after 6000.4.11f1 resolution
- *(vfx)* Exclude fork-only outcome-eval harness from PR branch
- Merge latest develop workflow updates
- *(work)* Record VFX integration delivery status
- Merge v0.13.0 release updates
- Merge latest develop integrations
- *(work)* Record VFX integration pull request
- *(work)* Record release 0.14.0 scope
## [0.13.0] - 2026-09-29

### 🚀 Features

- Add Timeline animation track editing and evaluation

### ⚙️ Miscellaneous Tasks

- *(auto-merge)* Enable auto-merge for PRs into develop

## [0.12.0] - 2026-06-23

### 🚀 Features

- Complete gwt spec implementation

## [0.11.5] - 2026-06-20

### 🚜 Refactor

- *(core)* Split bridge and lsp services

### 📚 Documentation

- *(skills)* Clarify unity-cli-usage — raw/tool call is primary, not fallback
- *(skills)* Correct typed-subcommand enumeration in unity-cli-usage
- Clarify contribution branch policy

## [0.11.4] - 2026-06-02

### 🐛 Bug Fixes

- *(ci)* Cargo test を --test-threads=1 で実行して env race を解消

### 📚 Documentation

- *(lessons)* Gwt-spec の集約 close 例外条項を追加
- *(skills)* Unity-asset-management の get_asset_info action を明記 (#206)

### ⚙️ Miscellaneous Tasks

- *(hooks)* Husky を auto-install して commit-msg を CI と一致させる
- *(hooks)* Pre-push を fmt check のみに絞る

## [0.11.3] - 2026-05-12

### 🐛 Bug Fixes

- *(release)* aarch64-unknown-linux-gnu ジョブを GitHub Actions の native ARM64 runner (`ubuntu-24.04-arm`) に切替。cross-compile 関連ステップ (gcc-aarch64-linux-gnu の apt インストール、`CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER` env) を削除し、`ort` (ONNX Runtime) が要求していた `libstdc++:arm64` の cross-link 問題を解消

## [0.11.2] - 2026-05-12

### 🐛 Bug Fixes

- *(reference)* fastembed の依存を `default-features = false` + `hf-hub-rustls-tls` + `ort-download-binaries` に切り替え、`openssl-sys` 依存を完全に除去。aarch64-unknown-linux-gnu の cross-build で発生していた `openssl` not found 問題を恒久的に解消し、GitHub Release のバイナリ upload を復旧
- *(release)* v0.11.1 で試した workflow 側の ARM64 OpenSSL インストールは Ubuntu 24 deb822 sources の制約で不安定だったため revert

## [0.11.1] - 2026-05-12

### 🐛 Bug Fixes

- *(release)* aarch64-unknown-linux-gnu cross-build で OpenSSL ARM64 ライブラリと pkg-config 環境変数を設定し、v0.11.0 で skip された GitHub Release バイナリ upload を復旧 (Ubuntu 24 deb822 形式により部分的に失敗 — v0.11.2 で rustls-tls 移行に再修正)

## [0.11.0] - 2026-05-12

### 🚀 Features

- *(reference)* UnityCsReference のローカルキャッシュ参照機構（Phase 1）
- *(reference)* Phase 2 - reference find-symbol と Phase 1 振り返り
- *(reference)* Phase 3 - reference diff と resolve-symbol-at（SPEC #188）
- *(reference)* Member-level シンボル抽出 MVP（Phase 4-A）
- *(reference)* Compute_line_diff を LCS / Myers 化（Phase 4-B）
- *(reference)* Extract_token_at_cursor を C# lexer 化（Phase 4-C）
- *(reference)* Reference fetch に zip fallback を追加（Phase 4-D）
- *(reference)* Vector embedding 検索 MVP（Phase 4-E）

### 🐛 Bug Fixes

- *(ci)* Upgrade to pnpm 10 for action-setup v6 compatibility
- *(ci)* Revert pnpm/action-setup to v5 for lockfile compatibility
- *(daemon)* Skip cross-compilation test when target is unavailable
- *(daemon)* Suppress unused import warning on Windows builds
- *(daemon)* Use compile probe to detect Windows target availability
- *(reference)* CI clippy 1.95 warnings と coverage gate を解消
- *(reference)* Clippy 1.95 useless-conversion を解消（Phase 4-E）
- *(release)* Guard closing issue collection
- *(runner)* Clippy 1.95 警告を解消（unused tool var と await_holding_lock attr 位置）
- *(unity-cli-bridge)* Align BridgeCommandStats accessibility
- Guard Unity 2022 editor scripts
- Guard Unity 2022.3 API differences

### 🎨 Styling

- *(daemon)* Apply rustfmt to cross-compilation test

### 🧪 Testing

- *(coverage)* Reference 系 / self_update / managed_binaries に追加テストを投入
- *(release)* Follow agents gh-pr paths

### ⚙️ Miscellaneous Tasks

- *(reference)* Test 残骸の .unity-cli-index/ を gitignore へ
- Add Unity 2022/6 manifest switch
- Apply cargo fmt to test imports and assert_eq formatting
- Ignore tests/fixtures/**/.unity-cli-index/
- Remove legacy hook scripts and hooks config from settings.json

## [0.10.0] - 2026-04-10

### 🚀 Features

- *(skills)* Introduce Skill Contract v1, unity-cli skills lint, dual plugin distribution (#160)
- *(skills)* Add unity development loop skill

### 🐛 Bug Fixes

- Resolve issue 137 and align unity project updates

### 🎨 Styling

- Format skill coverage tests

### 🧪 Testing

- *(skills)* Raise coverage and normalize workflow skill
- *(skill-routing)* Tighten runner rules

### ⚙️ Miscellaneous Tasks

- *(deps)* Add cargo ecosystem to dependabot config
- *(deps)* Bump pnpm/action-setup from 4 to 5
- *(deps)* Bump the npm_and_yarn group across 1 directory with 5 updates
- *(deps)* Bump codecov/codecov-action from 5 to 6
- *(deps)* Bump rustls-webpki in the cargo group across 1 directory
- *(deps)* Bump undici in the npm_and_yarn group across 1 directory
- *(deps)* Bump the npm_and_yarn group with 2 updates

## [0.9.0] - 2026-03-13

### 🚀 Features

- *(input)* Stabilize simulation e2e with batch host
- Add media perf benchmark and capture telemetry

### 🐛 Bug Fixes

- *(input)* Address review regressions
- *(ci)* Align skill contract checks with csharp edit docs

### 🚜 Refactor

- Remove speckit and local specs

### 📚 Documentation

- *(skills)* Strengthen unity csharp edit workflow

### 🎨 Styling

- *(lsp)* Format deterministic daemon stop test
- *(rust)* Format review fixes

### 🧪 Testing

- *(lsp)* Wait for daemon readiness before stop assertion
- *(daemon)* Cover timing response paths
- *(lsp)* Relax daemon stop polling under coverage
- *(lsp)* Wait for daemon socket before stop
- *(lsp)* Send stop request directly in daemon test
- *(lsp)* Make daemon stop test deterministic
- *(lsp)* Retry nonblocking daemon accept in CI
- *(lsp)* Isolate pid file cleanup checks

### ⚙️ Miscellaneous Tasks

- *(unity)* Update project editor version

## [0.7.3] - 2026-03-11

### 🐛 Bug Fixes

- Improve self-update logging with match expression

## [0.7.2] - 2026-03-11

### 🐛 Bug Fixes

- Use Path instead of PathBuf for borrowed references in self_update

## [0.7.1] - 2026-03-11

### 🐛 Bug Fixes

- Ensure self-update completes before process exit and prevent binary loss

## [0.7.0] - 2026-03-11

### 🚀 Features

- Add animator controller creation command
- Add animation clip and sprite atlas commands

### 📚 Documentation

- Add PATH setup instructions to Quick Install section

## [0.6.0] - 2026-03-11

### 🚀 Features

- Add install script and CLI auto-update on startup
## [0.5.1] - 2026-03-11

### 🐛 Bug Fixes

- *(ci)* Stabilize perf and daemon validation

### ⚙️ Miscellaneous Tasks

- Skip test workflow for main pull requests
- *(claude)* Update local settings
- Use local lsp publish for perf checks

## [0.5.0] - 2026-03-11

### 🐛 Bug Fixes

- *(ci)* Stabilize runtime tests and skill contract check
- *(ci)* Stabilize checks and keep unity e2e local-only
- *(ci)* Repair markdown docs and rust test stability
- *(ci)* Harden linux daemon checks

### 🚜 Refactor

- Modularize runtime and upgrade lsp to dotnet 10

### ⚙️ Miscellaneous Tasks

- Add codecov coverage reporting

## [0.4.1] - 2026-03-11

### 🐛 Bug Fixes

- *(ci)* Align unity-cli artifact names with detect_rid() convention

## [0.4.0] - 2026-03-11

### 🚀 Features

- *(auto-update)* Add managed daemon auto-update

### 📚 Documentation

- *(skills)* Align unity skills with Anthropic guidance

## [0.3.0] - 2026-03-10

### 🚀 Features

- Strengthen C# edit workflow
- *(ci)* Add cargo publish step to release workflow

### 🐛 Bug Fixes

- Retry transient lsp manifest fetches
- *(publish)* Restrict crate package to src and root files only

### 📚 Documentation

- Codify issue completion criteria
- Add OpenUPM install instructions to all READMEs

### 🧪 Testing

- Tighten E2E coverage

### ⚙️ Miscellaneous Tasks

- Ignore local cache directory

## [0.2.4] - 2026-03-06

### 🐛 Bug Fixes

- *(ci)* Skip lsp-perf job on release commits to avoid 404 race condition
- *(release)* Publish crate and align install docs
## [0.2.3] - 2026-03-05

### 🚀 Features

- Add gh skills sync skill for codex and claude
- *(cli)* Add strict schema introspection and action-aware validation
- *(cli)* Tighten schema variants and align issue-first spec templates

### 🐛 Bug Fixes

- *(ci)* Use PAT only for auto-merge to enable closing keywords

### ⚙️ Miscellaneous Tasks

- Add gh skills to project codex skills
- Add gh skills sync script
- *(spec)* Regenerate specs index for current repository state

## [0.2.2] - 2026-03-03

### 🐛 Bug Fixes

- *(plugin)* Remove invalid manifest fields that broke marketplace install (#57)
- *(bridge)* Separate compile errors from console errors, fix test filter and watchdog (#59)
- *(lsp)* Use github token for lsp manifest fetch
- *(ci)* Format lsp_manager test helper
## [0.2.1] - 2026-03-02

### 🐛 Bug Fixes

- Cross-platform path mismatch in capture handlers (#54)
- *(ci)* Release workflow now triggers on merge commits

### ⚙️ Miscellaneous Tasks

- Update specs index
## [0.2.0] - 2026-03-02

### 🚀 Features

- *(skills)* Add skill accuracy evaluation pipeline

### 🐛 Bug Fixes

- *(ci)* Stabilize lspd tests and lint failures

### 📚 Documentation

- *(claude)* Add workflow and task tracking templates
- Restructure README and add multilingual docs

### 🧪 Testing

- Improve coverage to 90 percent
- *(e2e)* Honor env host and wait for test completion
- *(lspd)* Relax brittle daemon response assertions

### ⚙️ Miscellaneous Tasks

- *(release)* Add linux arm64 artifacts
- *(docker)* Install tiktoken for perf scripts
- *(git)* Ignore local history artifacts

## [0.1.3] - 2026-02-26

### 🐛 Bug Fixes

- *(lsp)* Restore safe defaults and improve local tool errors

### ⚙️ Miscellaneous Tasks

- *(release)* V0.1.2
- Remove release-please references and enable auto-merge for develop→main
- *(tools)* Register csharp write tools and docs

## [0.1.2] - 2026-02-24

### 🐛 Bug Fixes

- *(release)* Include linux-arm64 LSP server binary in release pipeline

### ⚙️ Miscellaneous Tasks

- *(deps)* Bump the npm_and_yarn group with 5 updates
- *(deps)* Bump actions/checkout from 4 to 6
- *(deps)* Bump actions/setup-node from 4 to 6
- *(deps)* Bump actions/upload-artifact from 4 to 6
- *(deps)* Bump actions/download-artifact from 4 to 7
- *(deps)* Bump actions/setup-dotnet from 4 to 5

## [0.1.1] - 2026-02-24

### 🐛 Bug Fixes

- *(ci)* Align action versions in build-lsp job

### ⚙️ Miscellaneous Tasks

- *(release)* Add LSP server build and manifest to release pipeline

## [0.1.0] - 2026-02-23

### Features

- *(docker)* Add gh auth setup-git to entrypoint ([052ea97](https://github.com/akiojin/unity-cli/commit/052ea97))
- *(release)* Adopt gwt-style CI release flow and add git-cliff ([05c3286](https://github.com/akiojin/unity-cli/commit/05c3286))
- Persist LSP perf history and remove UNITY_CLI_UNITYD ([9de986b](https://github.com/akiojin/unity-cli/commit/9de986b))
- Add unityd control commands and reduce queue latency ([6455285](https://github.com/akiojin/unity-cli/commit/6455285))
- *(skills)* Add unity-cli bootstrap instructions ([77d4dc3](https://github.com/akiojin/unity-cli/commit/77d4dc3))
- **[breaking]** Complete unity-cli migration and remove MCP compatibility ([3b3fe01](https://github.com/akiojin/unity-cli/commit/3b3fe01))
- *(test)* Migrate Unity test project for unity-cli ([dc07a2b](https://github.com/akiojin/unity-cli/commit/dc07a2b))
- Rebuild skills as task-workflow units (13 skills, 1 agent) ([af9df77](https://github.com/akiojin/unity-cli/commit/af9df77))
- Apply GitHub repo settings and branch protection ([cb3bcb8](https://github.com/akiojin/unity-cli/commit/cb3bcb8))
- Resolve all follow-up tasks for unity-cli migration ([28d6724](https://github.com/akiojin/unity-cli/commit/28d6724))
- unity-cliへ開発環境一式を移行 ([c84ea73](https://github.com/akiojin/unity-cli/commit/c84ea73))
- Migrate UnityCliBridge/UPM + LSP rename and cargo install metadata ([f0171b4](https://github.com/akiojin/unity-cli/commit/f0171b4))

### Bug Fixes

- Sync lspd with develop merge state ([54baeaa](https://github.com/akiojin/unity-cli/commit/54baeaa))
- Restore unityd config and cli command wiring ([61db17a](https://github.com/akiojin/unity-cli/commit/61db17a))
- Support large LSP daemon responses and giga-file perf checks ([35e7771](https://github.com/akiojin/unity-cli/commit/35e7771))
- Include unityd module and restrict auto fallback ([707c033](https://github.com/akiojin/unity-cli/commit/707c033))
- Support screenshot base64 analysis and standardize e2e scene handling ([f36848f](https://github.com/akiojin/unity-cli/commit/f36848f))
- Restore migrated skill alias links ([977ef24](https://github.com/akiojin/unity-cli/commit/977ef24))
- *(lsp)* Stabilize bridge io and prebuilt daemon workflow ([56b6f53](https://github.com/akiojin/unity-cli/commit/56b6f53))
- Resolve remaining markdownlint MD060 errors in docs ([a89ba12](https://github.com/akiojin/unity-cli/commit/a89ba12))
- Resolve markdownlint MD060 table column style errors ([47f07c7](https://github.com/akiojin/unity-cli/commit/47f07c7))
- Resolve CI failures (fmt, lockfile, specs.md) ([0b7c967](https://github.com/akiojin/unity-cli/commit/0b7c967))

### Refactoring

- Make unityd mode always auto and align specs ([da5eda1](https://github.com/akiojin/unity-cli/commit/da5eda1))
- *(unity-bridge)* Resolve issue #20 and remove legacy Mcp remnants ([901453d](https://github.com/akiojin/unity-cli/commit/901453d))
- *(release)* Rewrite /release command with git-cliff automation ([1082cde](https://github.com/akiojin/unity-cli/commit/1082cde))
- Flatten UnityCliBridge directory structure ([54f1959](https://github.com/akiojin/unity-cli/commit/54f1959))

### Documentation

- Refresh specs index for active requirement ([9e49567](https://github.com/akiojin/unity-cli/commit/9e49567))
- Consolidate docs and package readmes ([c3aad97](https://github.com/akiojin/unity-cli/commit/c3aad97))
- Document legacy shim rationale and removal criteria ([2431ecd](https://github.com/akiojin/unity-cli/commit/2431ecd))
- Add baseline policy and diff inventory for MCP→CLI migration ([b7632c5](https://github.com/akiojin/unity-cli/commit/b7632c5))

### Testing

- Add full tool E2E and LSP performance checks ([91cad13](https://github.com/akiojin/unity-cli/commit/91cad13))

### CI

- Trigger lint workflow re-run ([0eb38f4](https://github.com/akiojin/unity-cli/commit/0eb38f4))
