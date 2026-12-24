"""Keep the Player runtime bridge out of non-Development builds (Issue #581).

python -m unittest discover -s tests/scripts -p test_runtime_bridge_release_strip.py -v
"""

import json
from pathlib import Path
import unittest


PACKAGE = Path(__file__).resolve().parents[2] / "UnityCliBridge/Packages/unity-cli-bridge"


class RuntimeBridgeReleaseStripTest(unittest.TestCase):
    def test_runtime_bridge_asmdef_requires_define_and_development_build(self):
        asmdef = json.loads(
            (PACKAGE / "RuntimeBridge/UnityCliBridge.RuntimeBridge.asmdef").read_text(encoding="utf-8-sig")
        )
        self.assertEqual(
            asmdef["defineConstraints"],
            ["UNITY_CLI_RUNTIME", "DEVELOPMENT_BUILD || UNITY_EDITOR || UNITY_CLI_DEVELOPMENT_PLAYER"],
        )

    def test_shared_runtime_assembly_does_not_reference_the_bridge(self):
        asmdef = json.loads(
            (PACKAGE / "Runtime/UnityCliBridge.Runtime.asmdef").read_text(encoding="utf-8-sig")
        )
        self.assertNotIn("UnityCliBridge.RuntimeBridge", asmdef.get("references", []))


if __name__ == "__main__":
    unittest.main()
