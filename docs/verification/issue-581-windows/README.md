# Issue #581 on Windows: the runtime bridge ships only in Development Builds

PR #583 verified the fix on macOS with Mono only. This run covers what it left
open: Windows Standalone, IL2CPP, and `link.xml` copied into the project.

- Date: 2026-12-07 (UTC 09:16 to 09:40)
- Host: Windows 11 Pro 10.0.26300, x64
- Bridge package: 0.20.0, at `develop` `0ec3e9a` (no package change since v0.20.0)
- CLI: `unity-cli` 0.20.0 (release build)
- Editors: 6000.0.85f2, 6000.3.30f1, 6000.6.12f1 (Windows Build Support with Mono and IL2CPP)
- Runner: `scripts/e2e-runtime-strip.py`, raw rows in [`results.json`](results.json)

## Result

No defect found. All 18 builds behave as designed.

| Editor      | Backend | Build    | Bridge code in the output | Stamp   | Bridge listener | Lockfile | Result |
| ----------- | ------- | -------- | ------------------------- | ------- | --------------- | -------- | ------ |
| 6000.0.85f2 | Mono    | release  | absent (no DLL)           | absent  | none            | none     | PASS   |
| 6000.0.85f2 | Mono    | dev      | present (DLL)             | present | 127.0.0.1:6401  | written  | PASS   |
| 6000.0.85f2 | Mono    | nodefine | absent (no DLL)           | absent  | none            | none     | PASS   |
| 6000.0.85f2 | IL2CPP  | release  | absent (no bridge C++)    | absent  | none            | none     | PASS   |
| 6000.0.85f2 | IL2CPP  | dev      | present (2 bridge C++)    | present | 127.0.0.1:6400  | written  | PASS   |
| 6000.0.85f2 | IL2CPP  | nodefine | absent (no bridge C++)    | absent  | none            | none     | PASS   |
| 6000.3.30f1 | Mono    | release  | absent (no DLL)           | absent  | none            | none     | PASS   |
| 6000.3.30f1 | Mono    | dev      | present (DLL)             | present | 127.0.0.1:6400  | written  | PASS   |
| 6000.3.30f1 | Mono    | nodefine | absent (no DLL)           | absent  | none            | none     | PASS   |
| 6000.3.30f1 | IL2CPP  | release  | absent (no bridge C++)    | absent  | none            | none     | PASS   |
| 6000.3.30f1 | IL2CPP  | dev      | present (2 bridge C++)    | present | 127.0.0.1:6400  | written  | PASS   |
| 6000.3.30f1 | IL2CPP  | nodefine | absent (no bridge C++)    | absent  | none            | none     | PASS   |
| 6000.6.12f1 | Mono    | release  | absent (no DLL)           | absent  | none            | none     | PASS   |
| 6000.6.12f1 | Mono    | dev      | present (DLL)             | present | 127.0.0.1:6402  | written  | PASS   |
| 6000.6.12f1 | Mono    | nodefine | absent (no DLL)           | absent  | none            | none     | PASS   |
| 6000.6.12f1 | IL2CPP  | release  | absent (no bridge C++)    | absent  | none            | none     | PASS   |
| 6000.6.12f1 | IL2CPP  | dev      | present (2 bridge C++)    | present | 127.0.0.1:6400  | written  | PASS   |
| 6000.6.12f1 | IL2CPP  | nodefine | absent (no bridge C++)    | absent  | none            | none     | PASS   |

Builds, all for `StandaloneWindows64` from the same throwaway project:

- `release`: `UNITY_CLI_RUNTIME` defined, not a Development Build. This is the case of Issue #581.
- `dev`: `UNITY_CLI_RUNTIME` defined, Development Build. Positive control.
- `nodefine`: Development Build without the define.

## What was checked

The evidence is the build output itself, following
`docs/design/runtime-player.md` section 6.

- **File names**: `UnityCliBridge.RuntimeBridge.dll` under `*_Data/Managed` (Mono).
- **Marker strings in every shipped file**, as ASCII/UTF-8 and UTF-16:
  `UnityCliBridge.RuntimeBridge`, `UnityCliRuntime`, `RuntimeBridgeHost`,
  `PlayerLockfile` for the bridge, and `RuntimeStamp`, `bridgeVersion` for the
  stamp. For IL2CPP this covers `GameAssembly.dll`, `global-metadata.dat` and the
  serialized assets.
- **IL2CPP generated C++** (`il2cppOutput`): no file named after the bridge
  assembly and no bridge marker in any generated file for `release` and
  `nodefine`; two bridge files in `dev`.
- **Controls**: a string from unguarded game code must be found in every build
  (otherwise the scan proves nothing), and the `dev` build must contain every
  marker. Both held in all 18 builds.
- **Build log**: `Runtime bridge NOT included` / `INCLUDED` from `RuntimeBuildStamp`.
- **Running the Player**:
  - `release` and `nodefine`: the Player starts, opens no bridge listener, writes
    no lockfile under `~/.unity-cli/players/`, and logs no bridge line.
  - `dev`: the Player listens on loopback and writes its lockfile.
    `unity-cli --target player` runs a project tool (`[UnityCliTool]` with
    `Targets = ToolTargets.Player`) and `scripts/e2e-player-runtime.py` passes
    (10 built-in tools, logs, PNG capture, `quit_player`). The lockfile is
    removed on exit.

A Development Player also listens on `0.0.0.0:55000` and up. That is Unity's own
PlayerConnection (profiler and debugger), present without the bridge too, and it
is reported separately from the bridge listener.

## Project settings that were exercised

- **`link.xml` copied into the project**: the package's
  `RuntimeBridge/link.xml` was copied to `Assets/link.xml` as its header
  instructs, with an entry for the project's own tool class added. Managed
  Stripping Level was High. The `release` and `nodefine` builds succeed although
  the bridge assembly named in `link.xml` does not exist, on both backends: the
  `ignoreIfMissing="1"` entry works. In `dev` builds the bridge and the project
  tool survive High stripping and the tool is callable.
- **Game code that touches `UnityCliRuntime`**: wrapped in
  `#if UNITY_CLI_RUNTIME && (DEVELOPMENT_BUILD || UNITY_EDITOR)` as documented. It
  compiles out of `release` and `nodefine` builds and runs in `dev` builds.
- **Shared assembly**: `UnityCliBridge.Runtime.dll` (the `[UnityCliTool]`
  attributes, no listener code) is a separate assembly and is not part of the
  rule of Issue #581. At High stripping it was removed from the Mono `release`
  and `nodefine` outputs as unused.

## Not verified

- **Linux target**: no installed Editor has Linux Build Support
  (`LinuxStandaloneSupport`), so `StandaloneLinux64` cannot be built on this
  host. The runner records it as `SKIP` and builds it when the module is present
  (`--targets linux64`); starting a Linux Player additionally needs a Linux host.
- **Unity 2022.3**: not installed on this host.
- **Other stripping levels and platforms** (Minimal/Low/Medium, Android, macOS
  IL2CPP) were not built.

## Reproduce

```bash
cargo build --release
python scripts/e2e-runtime-strip.py \
  --editor "C:/Program Files/Unity/Hub/Editor/6000.3.30f1" \
  --work E:/tmp/strip --targets win64 linux64 --run \
  --cli target/release/unity-cli.exe
```

`--work` holds the generated project and the builds (about 5 GB per Editor with
both backends). Use a short path: IL2CPP output paths are long.
