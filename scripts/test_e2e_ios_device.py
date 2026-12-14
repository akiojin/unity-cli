import runpy
import unittest
from pathlib import Path

e2e = runpy.run_path(str(Path(__file__).with_name("e2e-ios-device.py")))


class DeviceTests(unittest.TestCase):
    def test_skip_disconnected(self):
        self.assertIsNone(e2e["select"]([{"connected": False}], None))

    def test_avoid_wrong_phone(self):
        phones = [dict(serial=s, connected=True, pairing="unknown", transport="usb") for s in ("a", "b")]
        with self.assertRaises(RuntimeError):
            e2e["select"](phones, None)
        self.assertEqual("b", e2e["select"](phones, "b"))
        phones[1]["pairing"] = "unpaired"
        with self.assertRaises(RuntimeError):
            e2e["select"](phones, "b")

    def test_player_surface(self):
        player = {"name": "get_hierarchy", "target": "player"}
        e2e["check_tools"]([player])
        for bad in ([], [player, {"name": "eval_csharp", "target": "player"}],
                    [player, {"name": "other", "target": "editor"}]):
            with self.assertRaises(RuntimeError):
                e2e["check_tools"](bad)
