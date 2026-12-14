# iOS Development Player over USB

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
