import runpy
import unittest
from pathlib import Path

android = runpy.run_path(str(Path(__file__).with_name("e2e-android-device.py")))
ios = runpy.run_path(str(Path(__file__).with_name("e2e-ios-device.py")))


class AndroidDeviceTests(unittest.TestCase):
    def test_mixed_usb(self):
        rows = [dict(platform="android", transport="usb", connected=True, adbState="device", serial="a"),
                dict(platform="ios", transport="usb", connected=True, pairing="paired", serial="b")]
        self.assertEqual(android["select"](rows, None), "a")
        self.assertEqual(ios["select"](rows, None), "b")
        for state in ("offline", "unauthorized"):
            rows[0].update(adbState=state, guidance="Check USB")
            with self.assertRaisesRegex(RuntimeError, "Check USB"):
                android["select"](rows, "a")
        with self.assertRaises(RuntimeError):
            android["select"](rows, "b")
