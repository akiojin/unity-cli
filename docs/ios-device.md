# iOS Development Player over USB

## Build and install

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

## Selection and security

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

## Repeatable checks

With a running iOS Editor, use a dedicated project and test phone. The E2E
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

## Interpreting a connection attempt

| Observation | State | Action |
| --- | --- | --- |
| Authenticated Player pong | `ready` | Use the Player tools. |
| All candidate ports refuse the connection | `not-running` | Install or launch the app. USB cannot distinguish these cases. |
| Connection or ping times out | `unresponsive` | Unlock and foreground the app. Suspension is possible. |
| USB device absent or transport unavailable | `unreachable` | Check the cable and usbmuxd service. |
| Explicitly unpaired | `unreachable` | Unlock and trust this computer. |
| Authentication rejected | `unreachable` | Check the selected project and install its matching build. |

On macOS the CLI reads pairing status from `xcrun devicectl list devices` when available. Missing or unmatched information gives `unknown`. An authenticated ping still checks reachability. A past observation cannot establish that an app has exited.
