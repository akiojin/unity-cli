#!/usr/bin/env python3
"""Real-host check of CLI settings kept in EditorPrefs (auto-update on/off).

The Unity Editor writes `UnityCli.Cli.AutoUpdate` through the same class the
Project Settings page uses; `unity-cli` reads the EditorPrefs store directly.
This drives a real Editor and a real `unity-cli` binary and checks that:

- `unity-cli cli doctor` reports what the Editor stored, while the Editor is
  running and after it has quit
- auto-update really is skipped (no update-check stamp) when it is off in
  EditorPrefs, and really runs when it is on
- `UNITY_CLI_NO_AUTO_UPDATE=1` overrides EditorPrefs

The update checks use a throwaway UNITY_CLI_TOOLS_ROOT, so the installed
unity-cli is never touched. The EditorPrefs value found at the start is put
back at the end.

    python scripts/e2e-cli-settings.py --unity <Unity executable> \
        --project <Unity project with the bridge package> --cli <unity-cli> --out <dir>
"""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time

KEY = "UnityCli.Cli.AutoUpdate"
SETTINGS = ('typeof(UnityCliBridge.Core.UnityCliBridge).Assembly'
            '.GetType("UnityCliBridge.Settings.UnityCliUserSettings", true)'
            '.GetProperty("AutoUpdate", System.Reflection.BindingFlags.Static | System.Reflection.BindingFlags.NonPublic)')

parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
parser.add_argument("--unity", required=True, type=Path)
parser.add_argument("--project", required=True, type=Path)
parser.add_argument("--cli", required=True, type=Path)
parser.add_argument("--out", required=True, type=Path)
parser.add_argument("--port", type=int, default=6437)
args = parser.parse_args()
cli = args.cli.resolve()
out = args.out.resolve()
out.mkdir(parents=True, exist_ok=True)

base_env = {k: v for k, v in os.environ.items() if k != "UNITY_CLI_NO_AUTO_UPDATE"}
editor_env = dict(base_env, UNITY_CLI_PORT_OVERRIDE=str(args.port), UNITY_CLI_NO_AUTO_UPDATE="1")
checks = []


def check(name, ok, detail=""):
    checks.append({"name": name, "ok": bool(ok), "detail": str(detail)})
    print(("PASS  " if ok else "FAIL  ") + name + (f"  [{detail}]" if detail and not ok else ""), flush=True)


def run_cli(words, env=None, timeout=120):
    proc = subprocess.run([str(cli), *words, "--output", "json"], capture_output=True, text=True,
                          encoding="utf-8", errors="replace", timeout=timeout, env=env or base_env)
    try:
        return proc.returncode, json.loads(proc.stdout)
    except ValueError:
        return proc.returncode, {"raw": proc.stdout + proc.stderr}


def editor_call(words):
    env = dict(editor_env, UNITY_PROJECT_ROOT=str(args.project))
    return run_cli([*words, "--host", "127.0.0.1", "--port", str(args.port), "--timeout-ms", "30000"], env=env)


def evaluate(code):
    status, body = editor_call(["editor", "eval", "--mode", "statements", code])
    if status != 0:
        raise RuntimeError(f"eval failed: {body}")
    return body


def start_editor(name):
    editor = subprocess.Popen([str(args.unity), "-projectPath", str(args.project),
                               "-logFile", str(out / f"{name}.log")], env=editor_env)
    deadline = time.time() + 600
    while True:
        status, _ = editor_call(["system", "ping"])
        if status == 0:
            break
        if time.time() > deadline or editor.poll() is not None:
            raise RuntimeError("Editor did not come up")
        time.sleep(3)
    time.sleep(5)
    return editor


def quit_editor(editor):
    try:
        evaluate("UnityEditor.EditorApplication.delayCall += () => UnityEditor.EditorApplication.Exit(0);"
                 " UnityEditor.EditorApplication.update += () => UnityEditor.EditorApplication.Exit(0);")
    except Exception:
        pass
    try:
        editor.wait(timeout=90)
    except subprocess.TimeoutExpired:
        editor.kill()
        editor.wait(timeout=60)


def set_auto_update(value):
    evaluate(f"{SETTINGS}.SetValue(null, {'true' if value else 'false'});")


def doctor(env=None):
    status, body = run_cli(["cli", "doctor"], env=env)
    return (body.get("data") or {}).get("autoUpdate") if status == 0 else body


def update_check_started(name, env_extra=None):
    """Runs a command that may self-update against an empty tools root.

    Returns whether the update check ran (it leaves a LAST_UPDATE_CHECK stamp).
    """
    root = out / "tools" / name
    shutil.rmtree(root, ignore_errors=True)
    root.mkdir(parents=True)
    env = dict(base_env, UNITY_CLI_TOOLS_ROOT=str(root), **(env_extra or {}))
    run_cli(["tool", "list"], env=env, timeout=300)
    return bool(list(root.rglob("LAST_UPDATE_CHECK")))


original = None
editor = start_editor("editor-1")
try:
    body = evaluate(f'return UnityEditor.EditorPrefs.HasKey("{KEY}") ? '
                    f'(UnityEditor.EditorPrefs.GetBool("{KEY}", true) ? "true" : "false") : "absent";')
    original = next((word for word in ("absent", "true", "false") if f'"{word}"' in json.dumps(body)), None)
    check("original EditorPrefs value captured", original is not None, body)

    set_auto_update(False)
    stored = doctor()
    check("Editor running: off in the settings class -> cli doctor reports off from editorPrefs",
          stored == {"enabled": False, "source": "editorPrefs"}, stored)
    quit_editor(editor)
    check("Editor has quit", editor.poll() is not None)
    stored = doctor()
    check("no Editor running: cli doctor still reports off from editorPrefs",
          stored == {"enabled": False, "source": "editorPrefs"}, stored)
    check("off in EditorPrefs: no update check starts", not update_check_started("prefs-off"))

    editor = start_editor("editor-2")
    opened = evaluate('UnityEditor.SettingsService.OpenProjectSettings("Project/Unity CLI Bridge");'
                      ' return UnityEditor.EditorWindow.focusedWindow != null ? "opened" : "none";')
    check("settings page opens", "opened" in json.dumps(opened), opened)
    time.sleep(2)
    status, body = editor_call(["raw", "read_console", "--json", json.dumps({"logTypes": ["Error", "Exception"], "count": 20})])
    errors = json.dumps(body)
    check("settings page draws without console errors",
          "UnityCliBridgeSettingsProvider" not in errors and "UnityCliUserSettings" not in errors, errors[:400])

    set_auto_update(True)
    stored = doctor()
    check("on in the settings class -> cli doctor reports on from editorPrefs",
          stored == {"enabled": True, "source": "editorPrefs"}, stored)
    overridden = doctor(dict(base_env, UNITY_CLI_NO_AUTO_UPDATE="1"))
    check("UNITY_CLI_NO_AUTO_UPDATE=1 overrides on in EditorPrefs",
          overridden == {"enabled": False, "source": "env"}, overridden)
    check("env opt-out: no update check starts",
          not update_check_started("env-off", {"UNITY_CLI_NO_AUTO_UPDATE": "1"}))
    check("on in EditorPrefs: the update check runs", update_check_started("prefs-on"))

    evaluate(f'UnityEditor.EditorPrefs.DeleteKey("{KEY}");')
    stored = doctor()
    check("key absent -> cli doctor reports on by default", stored == {"enabled": True, "source": "default"}, stored)
    check("default: the update check runs", update_check_started("default"))
finally:
    try:
        if editor.poll() is None:
            if original in ("true", "false"):
                evaluate(f'UnityEditor.EditorPrefs.SetBool("{KEY}", {original});')
            elif original == "absent":
                evaluate(f'UnityEditor.EditorPrefs.DeleteKey("{KEY}");')
            check("original EditorPrefs value restored", original is not None, original)
    finally:
        quit_editor(editor)
    (out / "results.json").write_text(json.dumps({"original": original, "checks": checks}, indent=2) + "\n",
                                      encoding="utf-8")

failed = [c["name"] for c in checks if not c["ok"]]
print(f"{len(checks) - len(failed)} passed, {len(failed)} failed")
sys.exit(1 if failed else 0)
