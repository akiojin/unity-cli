#!/usr/bin/env python3
"""Build, install and verify a Development APK on a USB Android device."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import time


def select(rows, requested):
    devices = [row for row in rows if row.get("platform") == "android"
               and row["connected"] and row["transport"] == "usb"
               and (not requested or requested == row["serial"])]
    if len(devices) != 1:
        raise RuntimeError("Select one connected Android phone with --device")
    if devices[0].get("adbState") != "device":
        raise RuntimeError(devices[0]["guidance"])
    return devices[0]["serial"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", default="unity-cli")
    parser.add_argument("--device", default=os.getenv("UNITY_CLI_DEVICE"))
    parser.add_argument("--project-path", type=Path, default=Path.cwd())
    parser.add_argument("--port", type=int, default=6400)
    parser.add_argument("--scene", action="append")
    parser.add_argument("--output", type=Path)
    parser.add_argument("--build-id", help="Resume a build_player job in this project")
    parser.add_argument("--package", required=True, help="Android application ID")
    parser.add_argument("--replace", action="store_true", help="Update an existing test install")
    args = parser.parse_args()
    if not re.fullmatch(r"[a-zA-Z][\w]*(?:\.[a-zA-Z][\w]*)+", args.package, re.ASCII):
        parser.error("Invalid package")
    env = dict(os.environ, UNITY_CLI_NO_AUTO_UPDATE="1")
    for key in ("UNITY_CLI_DEVICE", "UNITY_CLI_TARGET", "UNITY_CLI_HOST",
                "UNITY_CLI_PORT", "UNITY_CLI_PORT_OVERRIDE"):
        env.pop(key, None)

    def cli(*cmd):
        result = subprocess.run([args.cli, "--project-path", str(args.project_path.resolve()),
                                 "--output", "json", *cmd], env=env, capture_output=True, timeout=90)
        response = json.loads(result.stdout)
        if result.returncode or not response["success"]:
            raise RuntimeError(response["errors"][0]["code"])
        return response["data"]

    def editor(tool, **params):
        return cli("--port", str(args.port), "raw", tool, "--json", json.dumps(params))

    doctor = cli("--target", "device", "doctor")
    serial = select(doctor["devices"], args.device)
    route = ["--target", "device", "--device", serial]

    def adb(*cmd):
        return subprocess.run([doctor["adb"]["path"], "-s", serial, *cmd],
                              capture_output=True, text=True, timeout=180, check=True).stdout

    build = args.build_id
    if not build:
        if not args.scene or not args.output or args.output.suffix.lower() != ".apk":
            parser.error("Supply --scene and --output FILE.apk or --build-id")
        build = editor("build_player", target="Android", development=True,
                       scenes=args.scene, outputPath=str(args.output.resolve()))["buildId"]
    print("build_player", build, flush=True)
    deadline = time.monotonic() + 3600
    while True:
        job = editor("get_build_status", buildId=build)
        if job["target"] == "Android" and job["state"] == "succeeded":
            break
        if job["state"] not in ("queued", "running") or time.monotonic() > deadline:
            raise RuntimeError("Android build did not succeed")
        time.sleep(3)
    apk = Path(job["outputPath"])
    if not apk.is_file() or apk.suffix.lower() != ".apk":
        raise RuntimeError("Expected an installable APK")
    adb("install", *(["-r"] if args.replace else []), str(apk))
    component = adb("shell", "cmd", "package", "resolve-activity", "--brief",
                    args.package).strip().splitlines()[-1]
    if not re.fullmatch(re.escape(args.package) + r"/[a-zA-Z0-9_.]+", component):
        raise RuntimeError("No launcher activity for the requested package")
    print(adb("shell", "am", "start", "-W", "-n", component), flush=True)
    deadline = time.monotonic() + 90
    while True:
        try:
            pong = cli(*route, "system", "ping")
            break
        except RuntimeError as error:
            if str(error) not in ("DEVICE_NOT_RUNNING", "DEVICE_UNRESPONSIVE") or time.monotonic() > deadline:
                raise
            time.sleep(2)
    if pong.get("endpointKind") != "player" or pong.get("message") != "pong":
        raise RuntimeError("Expected a Player pong")
    tools = cli(*route, "tool", "list")
    names = {t["name"] for t in tools}
    if ("get_hierarchy" not in names or names.intersection({"eval_csharp", "build_player"})
            or any(t.get("target") != "player" for t in tools)):
        raise RuntimeError("Unexpected Player tools")
    scene = cli(*route, "raw", "get_hierarchy", "--json", "{}")
    if not scene.get("sceneName") or not scene.get("hierarchy"):
        raise RuntimeError("Empty hierarchy")
    print("PASS", pong["message"], len(tools), "tools", scene["sceneName"])


if __name__ == "__main__":
    main()
