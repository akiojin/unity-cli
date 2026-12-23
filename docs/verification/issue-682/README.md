# Input replay and Step verification, 2026-12-23

Unity 6000.3.30f1 on macOS with Input System 1.20.1, driven through the real CLI.
The Player is a Mono Development Build of the
[sample game](../../examples/FrameReplay/ReplaySampleGame.cs). Player and Editor
ran in batchmode without graphics. No iOS, Android, IL2CPP or other Unity version
was tested.

Contract: [frame-replay](../../../specs/player/frame-replay.md) v1 r1.

| Criterion | Observation |
| --- | --- |
| AC-001 | Two replays of a 240-frame recording match. A 0.0001 position change at frame 137 is reported at frame 137. |
| AC-002 | Each one-frame Player step adds one logical frame. A reserved J press causes one jump in that frame. Frame and hash stay fixed while idle. Reserved D input applies in the render frames of logical frames 7 and 9. |
| AC-003 | Editor steps advance consecutive Unity frames and stay paused. Inputs at offsets 0, 1 and 3 apply in the first, second and fourth stepped frames. |
| AC-004 | Step reports `mode: Step` and `equalSpeedEvidence: false`. Its replay reports `baselineMode: Step`. |
| AC-005 | A stopped replay is incomplete. A recording with another build GUID is rejected without changing the game state. |

The exported recording also matches after restarting the same build. The 240-frame
runs took about 3984 ms for 3983 ms of simulated time.

The Input System skips player updates while the Editor is paused, including
during `EditorApplication.Step`. The first Editor run therefore advanced frames
without applying input. `step_game` now enables those updates only while stepping.

Results: [player.json](player.json), [editor.json](editor.json). Reproduce with
[verify.py](verify.py), a built sample Player and a project containing the package:

```sh
python3 verify.py player /path/Replay.app /path/unity-cli player.json
python3 verify.py editor /path/Unity /path/project /path/unity-cli editor.json
```
