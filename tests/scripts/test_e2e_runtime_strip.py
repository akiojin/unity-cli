"""Host-free checks of the runtime strip verifier (scripts/e2e-runtime-strip.py)."""
import importlib.util
from pathlib import Path
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
spec = importlib.util.spec_from_file_location("runtime_strip", ROOT / "scripts/e2e-runtime-strip.py")
strip = importlib.util.module_from_spec(spec)
spec.loader.exec_module(strip)


class RuntimeStripVerifierTest(unittest.TestCase):
    def test_all_build_combinations_and_release_after_positive_control(self):
        cases = [(v["development"], v["define"], v["bridge"]) for v in strip.VARIANTS.values()]
        self.assertEqual(cases[:2], [(True, True, True), (False, True, False)])
        self.assertCountEqual(cases, [(dev, opt, dev and opt) for dev in (True, False) for opt in (True, False)])

    def make_build(self, root, backend, bridge):
        data = root / "StripProbe_Data"
        (data / "Managed").mkdir(parents=True)
        (root / "StripProbe.exe").write_bytes(b"MZ")
        game = b"..StripProbeAlwaysPresent.." + (b"StripProbeDevOnlyConfig UnityCliRuntime" if bridge else b"")
        if backend == "mono":
            (data / "Managed/Assembly-CSharp.dll").write_bytes(game)
            if bridge:
                (data / "Managed/UnityCliBridge.RuntimeBridge.dll").write_bytes(b"RuntimeBridgeHost PlayerLockfile")
        else:
            (root / "GameAssembly.dll").write_bytes(b"native")
            (data / "global-metadata.dat").write_bytes(game + (b" UnityCliBridge.RuntimeBridge" if bridge else b""))
            cpp = root / "StripProbe_BackUpThisFolder_ButDontShipItWithYourGame/il2cppOutput"
            cpp.mkdir(parents=True)
            (cpp / "Assembly-CSharp.cpp").write_bytes(b"// game")
            if bridge:
                (cpp / "UnityCliBridge.RuntimeBridge.cpp").write_bytes(b"RuntimeBridgeHost")
        if bridge:
            # The stamp travels as UTF-16 in some serialized files; the scan covers both.
            (data / "resources.assets").write_bytes("RuntimeStamp bridgeVersion".encode("utf-16-le"))
        log = root.parent / (root.name + ".log")
        log.write_text("[unity-cli] Runtime bridge " + ("INCLUDED" if bridge else "NOT included") + " in this build")
        return log

    def test_expected_builds_pass_for_both_backends(self):
        for backend in ("mono", "il2cpp"):
            for variant, spec_ in strip.VARIANTS.items():
                with self.subTest(backend=backend, variant=variant), tempfile.TemporaryDirectory() as tmp:
                    root = Path(tmp) / "build"
                    log = self.make_build(root, backend, spec_["bridge"])
                    facts, failures = strip.inspect(root, backend, variant, log)
                    self.assertEqual(failures, [])
                    self.assertEqual(bool(facts["bridgeMarkerFiles"]), spec_["bridge"])

    def test_bridge_left_in_a_release_build_fails(self):
        for backend in ("mono", "il2cpp"):
            with self.subTest(backend=backend), tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp) / "build"
                log = self.make_build(root, backend, bridge=True)
                _, failures = strip.inspect(root, backend, "release", log)
                self.assertTrue(any("bridge markers present=True" in f for f in failures), failures)
                self.assertTrue(any("stamp markers present=True" in f for f in failures), failures)

    def test_bridge_missing_from_a_development_build_fails(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "build"
            log = self.make_build(root, "mono", bridge=False)
            _, failures = strip.inspect(root, "mono", "dev", log)
            self.assertTrue(any("expected True" in f for f in failures), failures)

    def test_scan_that_cannot_see_game_code_proves_nothing(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "build"
            log = self.make_build(root, "mono", bridge=False)
            (root / "StripProbe_Data/Managed/Assembly-CSharp.dll").write_bytes(b"encrypted")
            _, failures = strip.inspect(root, "mono", "release", log)
            self.assertTrue(any("proves nothing" in f for f in failures), failures)

    def test_do_not_ship_folders_are_not_counted_as_shipped(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "build"
            log = self.make_build(root, "il2cpp", bridge=False)
            side = root / "StripProbe_BurstDebugInformation_DoNotShip"
            side.mkdir()
            (side / "x.txt").write_bytes(b"UnityCliRuntime")
            facts, failures = strip.inspect(root, "il2cpp", "release", log)
            self.assertEqual(failures, [])
            self.assertEqual(facts["bridgeMarkerFiles"], [])

    def test_unity_player_connection_is_not_the_bridge(self):
        self.assertTrue(strip.is_player_connection("0.0.0.0:55000"))
        self.assertTrue(strip.is_player_connection("0.0.0.0:55002"))
        self.assertFalse(strip.is_player_connection("127.0.0.1:6400"))
        self.assertFalse(strip.is_player_connection("0.0.0.0:6400"))


if __name__ == "__main__":
    unittest.main()
