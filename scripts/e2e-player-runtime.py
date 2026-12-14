#!/usr/bin/env python3
"""Smoke-test and quit a running Unity Development Player."""

import argparse
import base64
import binascii
import json
import os
from pathlib import Path
import subprocess


BUILTINS = {
    "ping", "list_tools", "get_logs", "clear_logs", "get_hierarchy",
    "find_gameobject", "get_gameobject_details", "get_component_values",
    "take_screenshot", "quit_player",
    "input_keyboard", "input_mouse", "input_gamepad", "input_touch", "create_input_sequence",
    "start_frame_trace", "stop_frame_trace", "get_frame_trace",
}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", default="unity-cli", help="unity-cli executable")
    parser.add_argument("--project-path", type=Path, help="select a specific Player project")
    parser.add_argument("--screenshot", type=Path, help="save the verified PNG to a new file")
    args = parser.parse_args()
    env = dict(os.environ, UNITY_CLI_NO_AUTO_UPDATE="1")
    # Let unity-cli validate the lockfile, select a live Player and load its token.
    for key in ("UNITY_CLI_HOST", "UNITY_CLI_PORT", "UNITY_CLI_AUTH_TOKEN_FILE"):
        env.pop(key, None)
    command = [args.cli, "--target", "player", "--output", "json", "--timeout-ms", "10000"]
    if args.project_path:
        command.extend(["--project-path", str(args.project_path)])

    def invoke(*arguments):
        result = subprocess.run(
            [*command, *arguments], env=env, capture_output=True, text=True, timeout=30,
        )
        try:
            response = json.loads(result.stdout)
        except ValueError as error:
            raise RuntimeError(f"{' '.join(arguments)}: {result.stderr.strip() or error}") from error
        if result.returncode or not response.get("success"):
            raise RuntimeError(f"{' '.join(arguments)}: {response.get('errors')}")
        return response["data"]

    try:
        ping = invoke("system", "ping")
        if ping.get("endpointKind") != "player":
            raise RuntimeError("ping did not identify a Player")

        tools = invoke("tool", "list")
        builtins = {tool["name"] for tool in tools if tool["source"] == "builtin"}
        if builtins != BUILTINS or any(tool.get("target") != "player" for tool in tools):
            raise RuntimeError(f"unexpected Player catalog: missing={BUILTINS - builtins}, extra={builtins - BUILTINS}")

        logs = invoke("tool", "call", "get_logs", "--json", '{"count":10}')
        if not isinstance(logs.get("logs"), list):
            raise RuntimeError("get_logs did not return a log array")

        invoke("tool", "call", "start_frame_trace", "--json", '{"mode":"Replay"}')
        try:
            screenshot = invoke("tool", "call", "take_screenshot")
        finally:
            invoke("tool", "call", "stop_frame_trace")
        trace = invoke("tool", "call", "get_frame_trace")
        if not trace["capture"] or not trace["total"] or trace["missing"]:
            raise RuntimeError("Screenshot was not captured in a continuous frame trace")
        png = base64.b64decode(screenshot["data"], validate=True)
        if screenshot.get("format") != "png" or not png.startswith(b"\x89PNG\r\n\x1a\n"):
            raise RuntimeError("take_screenshot did not return a PNG")
        if args.screenshot:
            with args.screenshot.open("xb") as output:
                output.write(png)

        invoke("tool", "call", "quit_player")
    except (RuntimeError, OSError, subprocess.TimeoutExpired, KeyError, binascii.Error) as error:
        parser.exit(1, f"Player runtime smoke test failed: {error}\n")
    print(f"Verified {len(builtins)} Player builtins, runtime logs, and PNG capture. Player acknowledged quit.")


if __name__ == "__main__":
    main()
