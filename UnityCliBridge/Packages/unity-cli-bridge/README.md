# Unity CLI Bridge

Read this in Japanese: [README.ja.md](./README.ja.md)

Unity Editor bridge package for `unity-cli` automation workflows.

This package exposes editor operations (for example listing and modifying components) through the Unity TCP command interface used by `unity-cli`.

## Supported Unity Versions

- Unity 6
- Unity 2022.3 LTS

## Installation

- Open Unity Package Manager and choose “Add package from Git URL…”.
- Use this URL (UPM subfolder):

```
https://github.com/akiojin/unity-cli.git?path=UnityCliBridge/Packages/unity-cli-bridge
```

## Features

- Component operations: add, remove, modify, and list components on GameObjects.
- Type-safe value conversion for common Unity types (Vector2/3, Color, Quaternion, enums).
- Extensible editor handlers designed for CLI/TCP command execution.

## Project settings

Use **Project Settings → Unity CLI Bridge** to set the host and port. Unity stores
`unityHost` and `port` in `ProjectSettings/UnityCliBridgeSettings.asset`.

Turn on **Log connections** there (`logConnections`, off by default) to debug a
connection: the Console then shows every client connecting and disconnecting.

The deprecated `UnityCliBridgeSettings.Load()` still reads
`ProjectSettings/UnityCliBridgeSettings.json` when called explicitly. The CLI
ignores `tokenBudget`, `searchDefaults`, `writePolicy` and `storePath`.
Do not rely on that file to restrict writes. The legacy helpers
`CSharpTextFilter` and `PathPolicy.IsAllowedWritePath` are also deprecated.
Check for custom callers before removing an existing JSON file.

## Directory Structure

- `Editor/`: CLI command handlers and editor-side logic.
- `Tests/`: Editor test sources.
- `README.md` / `README.ja.md`: Package overview and usage.

## License

MIT

## License Attribution

When redistributing this package or including it in published projects, the MIT license requires you to include the copyright and permission notice. A full attribution guide with templates is available at [`ATTRIBUTION.md`](../../../../ATTRIBUTION.md) in the repository root.

Example attribution text:

```
This product includes software developed by akiojin.
unity-cli - https://github.com/akiojin/unity-cli
Licensed under the MIT License.
```

## Repository

GitHub: https://github.com/akiojin/unity-cli
