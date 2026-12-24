"""Issue #595 T13 only. Forward a single authenticated ping to a USB Player.

Set UNITY_CLI_DEVICE to the test phone UDID. Supply a private copy of the
foreground development Player's current session JSON using --session.
No session or device identifiers are printed. No network fallback.
"""
import argparse
import json
import os
from pathlib import Path
import plistlib
import select
import socket
import struct
import subprocess
import time

CLI = Path.home() / ".unity/tools/unity-cli/osx-arm64/unity-cli"
HEADER = struct.Struct("<IIII")


def read_exact(sock, size):
    buf = bytearray()
    while len(buf) < size:
        part = sock.recv(size - len(buf))
        if not part:
            raise EOFError("short usbmuxd reply")
        buf.extend(part)
    return bytes(buf)


def read_reply(sock):
    length, version, message, tag = HEADER.unpack(read_exact(sock, HEADER.size))
    if (version, message, tag) != (1, 8, 1) or not HEADER.size < length <= 1048576:
        raise ValueError("invalid usbmuxd reply header")
    return plistlib.loads(read_exact(sock, length - HEADER.size))


def request(sock, command, **args):
    sock.settimeout(5)
    sock.connect("/var/run/usbmuxd")
    payload = plistlib.dumps(dict(MessageType=command, ProgName="unity-cli-t13",
                                   ClientVersionString="unity-cli-t13", kLibUSBMuxVersion=3, **args))
    sock.sendall(HEADER.pack(HEADER.size + len(payload), 1, 8, 1) + payload)
    return read_reply(sock)


def select_usb(devices, udid):
    def norm(value):
        return value.replace("-", "").lower()

    matches = [d["DeviceID"] for d in devices
               if d["Properties"].get("ConnectionType") == "USB"
               and norm(d["Properties"].get("SerialNumber", "")) == norm(udid)]
    if not norm(udid) or len(matches) != 1:
        raise ValueError("expected one matching USB device")
    return matches[0]


def player_pong(result):
    data = result.get("data") or {}
    return (result.get("success") is True and data.get("message") == "pong"
            and data.get("endpointKind") == "player")


def ping(remote, session):
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        listener.listen(1)
        listener.settimeout(5)
        port = str(listener.getsockname()[1])
        env = {k: v for k, v in os.environ.items() if not k.startswith("UNITY_CLI_")}
        env["UNITY_CLI_AUTH_TOKEN_FILE"] = str(session)
        env["UNITY_CLI_NO_AUTO_UPDATE"] = "1"
        cmd = [str(CLI), "--target", "player", "--host", "127.0.0.1", "--port",
               port, "--output", "json", "--timeout-ms", "5000", "system", "ping"]
        with subprocess.Popen(cmd, env=env, stdout=subprocess.PIPE,
                              stderr=subprocess.DEVNULL) as proc:
            client, _ = listener.accept()
            listener.close()
            deadline = time.monotonic() + 7
            sent = received = 0
            with client:
                client.settimeout(5)
                while time.monotonic() < deadline:
                    ready, _, _ = select.select([client, remote], [], [], 1)
                    if ready:
                        src = ready[0]
                        data = src.recv(65536)
                        if not data:
                            break
                        (remote if src is client else client).sendall(data)
                        if src is client:
                            sent += len(data)
                        else:
                            received += len(data)
            output, _ = proc.communicate(timeout=6)
            reply = json.loads(output)
            if not sent or not received or proc.returncode or not player_pong(reply):
                raise ValueError("no verified Player pong")
            return sent, received


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--session", type=Path)
    args = parser.parse_args()
    with socket.socket(socket.AF_UNIX) as mux:
        devices = request(mux, "ListDevices")["DeviceList"]
    print("USB count:", sum(d["Properties"].get("ConnectionType") == "USB" for d in devices))
    device = select_usb(devices, os.environ.get("UNITY_CLI_DEVICE", ""))
    print("Matched test phone over USB")
    if not args.session:
        return
    if subprocess.check_output([str(CLI), "--version"], text=True).strip() != "unity-cli 0.22.0":
        raise ValueError("expected CLI 0.22.0")
    if args.session.stat().st_mode & 0o077:
        raise ValueError("session must be private")
    lock = json.loads(args.session.read_bytes())
    port = lock["port"]
    if (lock["kind"] != "player" or lock["host"] != "127.0.0.1"
            or not 6400 <= port <= 6420 or not lock.get("authToken")):
        raise ValueError("invalid loopback session")
    with socket.socket(socket.AF_UNIX) as remote:
        reply = request(remote, "Connect", DeviceID=device, PortNumber=socket.htons(port))
        print("USB Connect", port, "result", reply.get("Number"))
        if reply.get("Number") != 0:
            raise ValueError("usbmuxd rejected Connect")
        sent, received = ping(remote, args.session)
        print(f"USB to 127.0.0.1:{port}: sent={sent} received={received}")
        print("CLI 0.22.0: pong endpointKind=player")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, EOFError, KeyError, subprocess.SubprocessError) as exc:
        raise SystemExit(str(exc)) from None
