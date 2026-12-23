"""Check Issue #682 through the CLI. Usage: verify.py player APP CLI OUT | verify.py editor UNITY PROJECT CLI OUT"""

import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ENV = dict(os.environ, UNITY_CLI_NO_AUTO_UPDATE="1")
for key in ("UNITY_CLI_HOST", "UNITY_CLI_AUTH_TOKEN_FILE", "UNITY_CLI_TARGET"):
    ENV.pop(key, None)


def key(offset, name, action="press"):
    return {"frameOffset": offset, "type": "keyboard", "params": {"action": action, "key": name}}


class Client:
    def __init__(self, *command):
        self.command = [*command, "--output", "json", "raw"]

    def __call__(self, tool, fail=False, **args):
        done = subprocess.run([*self.command, tool, "--json", json.dumps(args)], env=ENV, text=True, capture_output=True)
        if fail:
            assert done.returncode != 0 or json.loads(done.stdout)["data"].get("status") == "error", done.stdout
            return {"exit": done.returncode, "output": json.loads(done.stdout)}
        assert done.returncode == 0, (tool, done.stdout, done.stderr)
        return json.loads(done.stdout)["data"]

    def ready(self, process, seconds=90):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            assert process.poll() is None, "process exited"
            if subprocess.run([*self.command, "ping"], env=ENV, capture_output=True).returncode == 0:
                return
            time.sleep(0.5)
        raise TimeoutError("bridge not ready")


def until(call, done, seconds=30):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        value = call()
        if done(value):
            return value
        time.sleep(0.1)
    raise TimeoutError(value)


def player(app, cli, out):
    ENV["UNITY_CLI_PLAYERS_DIR"] = tempfile.mkdtemp()
    call = Client(cli, "--target", "player")
    executable = next(Path(app, "Contents/MacOS").iterdir())

    def launch():
        process = subprocess.Popen([executable, "-batchmode", "-nographics", "-logFile", str(Path(out).with_suffix(".log"))], env=ENV)
        call.ready(process)
        return process

    def finish():
        return until(lambda: call("replay_results"), lambda r: not r["running"])

    def replay(**args):
        call("replay_play", **args)
        return finish()

    report = {}
    process = launch()
    try:
        call("replay_record", seed=42, frames=240)
        call("create_input_sequence", clock="render", mode="Replay", sequence=[
            key(0, "D"), key(20, "J"), key(40, "J", "release"), key(60, "D", "release"), key(61, "A"), key(120, "A", "release")])
        report["record"] = finish()
        recording = call("replay_export")
        assert len({tuple(row) for row in recording["inputs"]}) > 1, "input was not recorded"
        report["replays"] = [replay(), replay()]
        for run in report["replays"]:
            assert run["comparison"]["verdict"] == "match" and run["comparison"]["comparedFrames"] == 240
            assert run["mode"] == "Replay" and run["equalSpeedEvidence"], run
            assert run["state"] == report["record"]["state"]
        report["perturbed"] = replay(perturbFrame=137)
        assert report["perturbed"]["comparison"]["firstDivergence"]["frame"] == 137

        call("replay_play")
        report["stopped"] = call("replay_stop")
        assert report["stopped"]["comparison"]["verdict"] == "incomplete"

        foreign = json.loads(json.dumps(recording))
        foreign["conditions"]["buildGuid"] = "another"
        call("replay_import", recording=json.dumps(foreign))
        before = call("replay_results")["state"]
        report["foreignBuild"] = call("replay_play", fail=True)
        assert call("replay_results")["state"] == before

        call("replay_step_start", seed=42, frames=10)
        def settled():
            return until(lambda: call("replay_results"), lambda r: r["pendingFrames"] == 0)
        report["steps"] = [settled()]
        for index in range(4):
            time.sleep(0.2)
            idle = call("replay_results")
            previous = report["steps"][-1]
            assert (idle["frame"], idle["stateHash"]) == (previous["frame"], previous["stateHash"])
            inputs = {0: [key(0, "J")], 1: [key(0, "J", "release")]}.get(index)
            call("replay_step", frames=1, **({"inputs": json.dumps(inputs)} if inputs else {}))
            report["steps"].append(settled())
            assert report["steps"][-1]["frame"] == previous["frame"] + 1
        assert [s["state"]["jumps"] for s in report["steps"]] == [0, 1, 1, 1, 1]
        call("replay_step", frames=6, inputs=json.dumps([key(2, "D"), key(4, "D", "release")]))
        report["stepFinal"] = finish()
        frames = report["stepFrames"] = call("replay_frames")["frames"]
        assert [f["input"]["jump"] for f in frames] == [1] + [0] * 9
        assert [f["input"]["move"] for f in frames] == [0] * 6 + [1, 1, 0, 0]
        for change, logical in zip(report["stepFinal"]["stepInput"]["changes"], (7, 9)):
            assert change["appliedFrame"] == frames[logical - 1]["renderFrame"], change
        assert report["stepFinal"]["mode"] == "Step" and report["stepFinal"]["equalSpeedEvidence"] is False
        call("replay_export")
        report["replayOfStep"] = replay()
        assert report["replayOfStep"]["comparison"]["baselineMode"] == "Step"
        assert report["replayOfStep"]["comparison"]["verdict"] == "match"

        process.terminate()
        process.wait(20)
        process = launch()
        call("replay_import", recording=json.dumps(recording))
        report["afterRestart"] = replay()
        assert report["afterRestart"]["comparison"]["verdict"] == "match"
    finally:
        process.kill()
    return report


def editor(unity, project, cli, out):
    ENV.update(UNITY_CLI_PORT="6482", UNITY_CLI_ALLOW_BATCH_HOST="1")
    process = subprocess.Popen([unity, "-batchmode", "-nographics", "-projectPath", project,
                                "-logFile", str(Path(out).with_suffix(".log"))], env=ENV)
    call = Client(cli, "--project-path", project)
    report = {}
    try:
        call.ready(process)
        report["notPlaying"] = call("step_game", fail=True)
        call("play_game", delayMs=0)
        # Entering Play Mode reloads the domain and briefly drops the connection.
        until(lambda: subprocess.run([*call.command, "get_editor_state", "--json", "{}"], env=ENV, text=True, capture_output=True),
              lambda r: r.returncode == 0 and json.loads(r.stdout)["data"]["state"]["isPlaying"], 60)
        report["notPaused"] = call("step_game", fail=True)
        assert call("pause_game")["state"]["isPaused"]
        receipt = call("create_input_sequence", clock="render", mode="Step",
                       sequence=[key(0, "J"), key(1, "J", "release"), key(3, "D")])
        time.sleep(0.5)
        report["steps"] = [call("step_game") for _ in range(2)] + [call("step_game", frames=3)]
        frames = [f for step in report["steps"] for f in step["frames"]]
        start = report["steps"][0]["startFrame"]
        assert frames == list(range(start + 1, start + 6)), frames
        assert all(s["mode"] == "Step" and s["equalSpeedEvidence"] is False and s["state"]["isPaused"] for s in report["steps"])
        report["input"] = call("create_input_sequence", operation="status", sequenceId=receipt["sequenceId"])
        assert [c["appliedFrame"] for c in report["input"]["changes"]] == [frames[0], frames[1], frames[3]], report["input"]
        assert report["input"]["mode"] == "Step"
        time.sleep(0.5)
        report["next"] = call("step_game")
        assert report["next"]["startFrame"] == frames[-1]
        call("stop_game")
    finally:
        process.terminate()
        try:
            process.wait(20)
        except subprocess.TimeoutExpired:
            process.kill()
    return report


if __name__ == "__main__":
    result = {"player": player, "editor": editor}[sys.argv[1]](*sys.argv[2:])
    Path(sys.argv[-1]).write_text(json.dumps(result, indent=2, ensure_ascii=False) + "\n")
    print(sys.argv[1], "passed")
