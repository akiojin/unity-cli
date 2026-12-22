# BulletHell verification, 2026-12-22

Unity 6000.3.30f1 macOS Development Player, batchmode with graphics disabled,
vSync off, target 60 fps, timeScale 1. The target was not sustained. Median
frame intervals ranged from 50 to 66 ms. This measures a bot in that
environment. No human calibration was performed.

Batch, player scope, seeds 42 and 43 per condition. Success means no damage
for 240 frames at 2× bullet speed and density. The same seed restores enemy
phases and initial firing timers. Movement uses actual delta time.

| Delay in frames | Bot successes | Rate | Summary |
| ---: | ---: | ---: | --- |
| 0 | 2/2 | 100% | [Batch](batch/summary.json) |
| 1 | 0/2 | 0% | [Supplemental run](one-frame/summary.json) |
| 2 | 0/2 | 0% | [Batch](batch/summary.json) |
| 30 | 0/2 | 0% | [Batch](batch/summary.json) |

The two longer delays ended in hits before the first eligible dodge.
The supplemental run captured 20 inputs at a one-frame delay for seed 43.
The [interrupted Realtime Agent run](stopped/summary.json) used full scope.
It retained 13 frames and contributed zero completed trials.

Each summary's trial index maps to the adjacent `trial-<index>.jsonl.gz`.
Each line contains a page of frames with trial-wide statistics. All 692 frames
across the nine traces were checked for continuity and input delay.
