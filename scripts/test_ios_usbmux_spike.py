from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import socket
import tempfile
import struct
import unittest

from ios_usbmux_spike import CLI, ping, select_usb, read_exact, read_reply, player_pong


class SpikeTests(unittest.TestCase):
    @unittest.skipUnless(CLI.is_file(), "installed CLI required for relay smoke test")
    def test_cli_relay_with_simulated_player(self):
        def respond(sock):
            with sock:
                sock.settimeout(6)
                size = int.from_bytes(read_exact(sock, 4), "big")
                request = json.loads(read_exact(sock, size))
                self.assertEqual(request["type"], "ping")
                self.assertEqual(request["authToken"], "fixture")
                response = dict(id=request["id"], status="success", success=True,
                                result=dict(message="pong", endpointKind="player",
                                            bridgeVersion="0.22.0"))
                body = json.dumps(response).encode()
                sock.sendall(len(body).to_bytes(4, "big") + body)

        with tempfile.NamedTemporaryFile() as token, ThreadPoolExecutor(1) as pool:
            token.write(b'{"authToken":"fixture"}')
            token.flush()
            a, b = socket.socketpair()
            with a:
                result = pool.submit(respond, b)
                sent, received = ping(a, Path(token.name))
                self.assertGreater(sent, 0)
                self.assertGreater(received, 0)
                result.result()

    def test_target_must_be_wired(self):
        def device(i, kind, serial):
            return dict(DeviceID=i, Properties=dict(ConnectionType=kind, SerialNumber=serial))
        devices = [device(1, "Network", "ab-c"), device(2, "USB", "def")]
        with self.assertRaises(ValueError):
            select_usb(devices, "abc")
        self.assertEqual(select_usb(devices + [device(3, "USB", "AB-C")], "abc"), 3)

    def test_mux_rejects_truncated_and_wrong_tag(self):
        for data in (b"x", struct.pack("<IIII", 16, 1, 8, 77)):
            a, b = socket.socketpair()
            with a, b:
                a.sendall(data)
                a.shutdown(socket.SHUT_WR)
                with self.assertRaises((EOFError, ValueError)):
                    read_reply(b)

    def test_require_player(self):
        for kind in ("editor", None, "player"):
            result = dict(success=True, data=dict(endpointKind=kind, message="pong"))
            self.assertEqual(player_pong(result), kind == "player")
            result["success"] = False
            self.assertFalse(player_pong(result))
