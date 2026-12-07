"""Deferred bridge work must not depend on EditorApplication.delayCall (Issue #578).

A background Editor does not pump delayCall, so work deferred with it waits
until the Editor window is focused again. Editor code uses
EditorUpdateScheduler.OnNextUpdate (EditorApplication.update) instead.

python -m unittest discover -s tests/scripts -p test_bridge_no_delaycall.py -v
"""

from pathlib import Path
import re
import unittest


PACKAGE = Path(__file__).resolve().parents[2] / "UnityCliBridge/Packages/unity-cli-bridge"
SUBSCRIPTION = re.compile(r"EditorApplication\s*\.\s*delayCall\s*\+=")


class BridgeNoDelayCallTest(unittest.TestCase):
    def test_editor_code_never_subscribes_to_delay_call(self):
        offenders = []
        for path in sorted((PACKAGE / "Editor").rglob("*.cs")):
            for number, line in enumerate(path.read_text(encoding="utf-8-sig").splitlines(), 1):
                if SUBSCRIPTION.search(line.split("//")[0]):
                    offenders.append(f"{path.relative_to(PACKAGE).as_posix()}:{number}")
        self.assertEqual(offenders, [], "use EditorUpdateScheduler.OnNextUpdate instead of delayCall")

    def test_scheduler_runs_from_editor_update(self):
        source = (PACKAGE / "Editor/Helpers/EditorUpdateScheduler.cs").read_text(encoding="utf-8-sig")
        self.assertIn("EditorApplication.update += once", source)
        self.assertIn("EditorApplication.update -= once", source)


if __name__ == "__main__":
    unittest.main()
