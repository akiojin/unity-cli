#!/usr/bin/env python3
"""Build in a running iOS Editor, install and probe a USB Development Player."""
import argparse
import json
import os
from pathlib import Path
import plistlib
import subprocess
import sys
import time


def select(rows, serial):
    phones = [r for r in rows if r["connected"] and r["transport"] == "usb" and r.get("platform", "ios") == "ios"
              and (not serial or r["serial"] == serial)]
    if not phones:
        return None
    if len(phones) != 1:
        raise RuntimeError("Select one USB phone with --device")
    if phones[0]["pairing"] == "unpaired":
        raise RuntimeError("Unlock the phone and trust this Mac")
    return phones[0]["serial"]


def check_tools(rows):
    names = {t["name"] for t in rows}
    if ("get_hierarchy" not in names or names.intersection({"eval_csharp", "build_player"})
            or any(t.get("target") != "player" for t in rows)):
        raise RuntimeError("Unexpected Player tool list")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", default="unity-cli")
    parser.add_argument("--device", default=os.getenv("UNITY_CLI_DEVICE"))
    parser.add_argument("--project-path", type=Path, default=Path.cwd())
    parser.add_argument("--port", type=int, default=6400, help="Editor port")
    parser.add_argument("--scene", action="append")
    parser.add_argument("--output", type=Path)
    parser.add_argument("--build-id", help="Resume an existing build_player job")
    parser.add_argument("--check-rotation", action="store_true",
                        help="Require a running previous build and verify its rejection before install")
    args = parser.parse_args()
    if sys.platform != "darwin":
        print("SKIP iOS installation requires macOS")
        return
    project = args.project_path.resolve()
    env = dict(os.environ, UNITY_CLI_NO_AUTO_UPDATE="1")
    for key in ("UNITY_CLI_DEVICE", "UNITY_CLI_TARGET", "UNITY_CLI_HOST",
                "UNITY_CLI_PORT", "UNITY_CLI_PORT_OVERRIDE"):
        env.pop(key, None)

    def cli(*parts):
        result = subprocess.run([args.cli, "--output", "json", "--project-path", str(project),
                                 "--timeout-ms", "10000", *parts],
                                env=env, capture_output=True, timeout=45)
        response = json.loads(result.stdout)
        if result.returncode or not response["success"]:
            raise RuntimeError(response["errors"][0]["code"])
        return response["data"]

    phone = select(cli("devices"), args.device)
    if not phone:
        print("SKIP no matching USB phone connected")
        return

    def editor(tool, **params):
        return cli("--host", "127.0.0.1", "--port", str(args.port),
                   "raw", tool, "--json", json.dumps(params))

    route = ["--target", "device", "--device", phone]
    if args.check_rotation:
        if args.build_id:
            parser.error("Rotation requires a fresh build")
        if cli(*route, "system", "ping").get("endpointKind") != "player":
            raise RuntimeError("Start the previous Player before testing rotation")
    build = args.build_id
    if not build:
        if not args.scene or not args.output:
            parser.error("Supply --scene and --output or --build-id")
        build = editor("build_player", target="iOS", scenes=args.scene,
                       development=True, outputPath=str(args.output.resolve()))["buildId"]
    print("build_player", build, flush=True)
    until = time.monotonic() + 3600
    while True:
        job = editor("get_build_status", buildId=build)
        if job["state"] == "succeeded" and job["target"] == "iOS":
            break
        if job["state"] not in ("queued", "running") or time.monotonic() > until:
            raise RuntimeError("iOS build did not succeed")
        time.sleep(3)
    app = Path(job["outputPath"])
    bundle = plistlib.loads((app / "Info.plist").read_bytes())["CFBundleIdentifier"]

    def device(*command):
        attempts = 3 if command[0] == "process" else 1
        for i in range(attempts):
            if i:
                print("Retrying launch after installation", flush=True)
                time.sleep(3)
            result = subprocess.run(["xcrun", "devicectl", "device", *command[:2],
                                     "--device", phone, *command[2:]],
                                    capture_output=True, timeout=180)
            if result.returncode == 0:
                break
        if result.returncode:
            reason = "phone locked" if b"locked" in result.stderr.lower() else "check trust and Developer Mode"
            raise RuntimeError(f"devicectl {command[0]} failed ({reason})")
        print("PASS", *command[:2], flush=True)

    if args.check_rotation:
        try:
            cli(*route, "system", "ping")
        except RuntimeError as exc:
            if str(exc) != "UNAUTHORIZED":
                raise
            print("PASS previous Player rejected new credential", flush=True)
        else:
            raise RuntimeError("Previous Player accepted new credential")
    device("install", "app", str(app))
    device("process", "launch", "--terminate-existing", bundle)
    until = time.monotonic() + 90
    while True:
        try:
            pong = cli(*route, "system", "ping")
            break
        except RuntimeError as exc:
            if str(exc) not in ("DEVICE_NOT_RUNNING", "DEVICE_UNRESPONSIVE", "DEVICE_UNREACHABLE") or time.monotonic() > until:
                raise
            time.sleep(2)
    if pong.get("endpointKind") != "player":
        raise RuntimeError("Expected Player")
    tools = cli(*route, "tool", "list")
    check_tools(tools)
    hierarchy = cli(*route, "raw", "get_hierarchy", "--json", "{}")
    if not hierarchy.get("sceneName") or not hierarchy.get("hierarchy"):
        raise RuntimeError("Empty hierarchy")
    print(f"PASS USB Player ping, list_tools ({len(tools)}), get_hierarchy")


if __name__ == "__main__":
    try:
        main()
    except (RuntimeError, subprocess.TimeoutExpired) as exc:
        sys.exit("FAIL " + ("timeout" if isinstance(exc, subprocess.TimeoutExpired) else str(exc)))
