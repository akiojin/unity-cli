#!/usr/bin/env python3
"""Build real Players and check that the runtime bridge ships only in
Development Builds (Issue #581, specs/player/runtime-player.md AC-006).

For every Editor and scripting backend this builds the same throwaway project
four times, including a Release immediately after the positive control:

  dev       Development (positive control)      -> bridge and stamp present
  release   non-Development                     -> no bridge, no stamp
  nodefine  Development without the define      -> no bridge, no stamp
  neither   non-Development without the define  -> no bridge, no stamp

The project copies the package's link.xml into Assets/ and strips at High, so
the `ignoreIfMissing` entry is exercised too. Evidence is the build output
itself: file names, marker strings in every shipped file (ASCII and UTF-16),
and for IL2CPP the generated C++. With --run the Players are also started:
a release Player must not listen or write a lockfile, a Development Player
must answer `unity-cli --target player`.

python scripts/e2e-runtime-strip.py --editor "C:/Program Files/Unity/Hub/Editor/6000.3.30f1" \
    --work E:/tmp/strip --run --cli target/release/unity-cli.exe
"""

import argparse
import datetime
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
PACKAGE = ROOT / "UnityCliBridge/Packages/unity-cli-bridge"

# Names that exist only in the UnityCliBridge.RuntimeBridge assembly.
BRIDGE_MARKERS = [b"UnityCliBridge.RuntimeBridge", b"UnityCliRuntime", b"RuntimeBridgeHost", b"PlayerLockfile"]
# The build stamp: a Resources TextAsset and one of its JSON keys.
STAMP_MARKERS = [b"RuntimeStamp", b"bridgeVersion"]
# User code guarded by the same opt-in and build symbols as the bridge.
GUARDED_MARKER = b"StripProbeDevOnlyConfig"
# Unguarded user code: must survive in every build (the scan can see strings).
ALWAYS_MARKER = b"StripProbeAlwaysPresent"

VARIANTS = {
    "dev": {"development": True, "define": True, "bridge": True},
    "release": {"development": False, "define": True, "bridge": False},
    "nodefine": {"development": True, "define": False, "bridge": False},
    "neither": {"development": False, "define": False, "bridge": False},
}

TARGETS = {
    "win64": {"build_target": "StandaloneWindows64", "module": "windowsstandalonesupport", "exe": "StripProbe.exe"},
    "linux64": {"build_target": "StandaloneLinux64", "module": "LinuxStandaloneSupport", "exe": "StripProbe.x86_64"},
}

MODULES = [
    "animation", "audio", "imageconversion", "imgui", "jsonserialize", "physics", "physics2d",
    "screencapture", "ui", "uielements", "unitywebrequest",
]

BUILD_SCRIPT = r"""
using System;
using System.IO;
using System.Linq;
using UnityEditor;
using UnityEditor.Build;
using UnityEditor.Build.Reporting;
using UnityEditor.SceneManagement;
using UnityEngine;

public static class StripProbeBuild
{
    private static string Arg(string name)
    {
        var args = Environment.GetCommandLineArgs();
        var index = Array.IndexOf(args, name);
        return index >= 0 && index + 1 < args.Length ? args[index + 1] : null;
    }

    public static void Build()
    {
        try
        {
            var target = (BuildTarget)Enum.Parse(typeof(BuildTarget), Arg("-probeTarget"));
            var il2cpp = Arg("-probeBackend") == "il2cpp";
            var development = Arg("-probeDevelopment") == "1";
            var define = Arg("-probeDefine") == "1";
            var output = Arg("-probeOutput");

            var named = NamedBuildTarget.Standalone;
            PlayerSettings.SetScriptingBackend(named, il2cpp ? ScriptingImplementation.IL2CPP : ScriptingImplementation.Mono2x);
            PlayerSettings.SetManagedStrippingLevel(named, ManagedStrippingLevel.High);
            PlayerSettings.SetScriptingDefineSymbols(named, define ? "UNITY_CLI_RUNTIME" : string.Empty);
            PlayerSettings.productName = "StripProbe";
            PlayerSettings.fullScreenMode = FullScreenMode.Windowed;
            PlayerSettings.defaultScreenWidth = 640;
            PlayerSettings.defaultScreenHeight = 360;
            PlayerSettings.runInBackground = true;
            AssetDatabase.SaveAssets();

            const string scenePath = "Assets/Main.unity";
            if (!File.Exists(scenePath))
            {
                var scene = EditorSceneManager.NewScene(NewSceneSetup.DefaultGameObjects, NewSceneMode.Single);
                new GameObject("Probe").AddComponent<StripProbeBehaviour>();
                EditorSceneManager.SaveScene(scene, scenePath);
            }

            var options = new BuildPlayerOptions
            {
                scenes = new[] { scenePath },
                target = target,
                targetGroup = BuildTargetGroup.Standalone,
                locationPathName = output,
                options = (development ? BuildOptions.Development : BuildOptions.None) | BuildOptions.StrictMode | BuildOptions.CleanBuildCache,
#if UNITY_7000_0_OR_NEWER
                extraScriptingDefines = development && define ? new[] { "UNITY_CLI_DEVELOPMENT_PLAYER" } : Array.Empty<string>(),
#endif
            };
            var report = BuildPipeline.BuildPlayer(options);
            var summary = report.summary;
            Console.WriteLine("[strip-probe] result=" + summary.result + " errors=" + summary.totalErrors +
                " options=" + summary.options);
            EditorApplication.Exit(summary.result == BuildResult.Succeeded ? 0 : 3);
        }
        catch (Exception ex)
        {
            Console.WriteLine("[strip-probe] exception: " + ex);
            EditorApplication.Exit(4);
        }
    }
}
"""

PLAYER_SCRIPT = r"""
using UnityCliBridge.Tools;
using UnityEngine;

// Unguarded game code: present in every build.
public class StripProbeBehaviour : MonoBehaviour
{
    public const string Marker = "StripProbeAlwaysPresent";

    private void Start()
    {
        Debug.Log("[strip-probe] started " + Marker + " debug=" + Debug.isDebugBuild);
    }
}

public static class StripProbeTools
{
    [UnityCliTool("strip_probe_echo", Targets = ToolTargets.Player, Mutating = false)]
    public static string Echo(string text) => "echo:" + text;
}

#if UNITY_CLI_RUNTIME && (DEVELOPMENT_BUILD || UNITY_EDITOR || UNITY_CLI_DEVELOPMENT_PLAYER)
// The documented way to touch UnityCliRuntime from game code.
public static class StripProbeDevOnlyConfig
{
    [RuntimeInitializeOnLoadMethod(RuntimeInitializeLoadType.BeforeSceneLoad)]
    private static void Configure()
    {
        UnityCliBridge.RuntimeBridge.UnityCliRuntime.BindHost = "127.0.0.1";
        Debug.Log("[strip-probe] StripProbeDevOnlyConfig applied");
    }
}
#endif
"""

LINK_XML_USER = """  <assembly fullname="Assembly-CSharp">
    <type fullname="StripProbeTools" preserve="all"/>
    <type fullname="StripProbeBehaviour" preserve="all"/>
  </assembly>
</linker>"""


def log(message):
    print(f"[{datetime.datetime.now():%H:%M:%S}] {message}", flush=True)


def editor_paths(editor):
    editor = Path(editor)
    if editor.name.lower() == "unity.exe" or editor.is_file():
        binary = editor
    elif sys.platform == "darwin":
        binary = editor / "Unity.app/Contents/MacOS/Unity"
    else:
        binary = editor / "Editor/Unity.exe"
    data = binary.parent / "Data" if sys.platform != "darwin" else binary.parents[1]
    return binary, data


def editor_version(editor):
    # Hub layout: .../Editor/<version>/Editor/Unity.exe
    binary, _ = editor_paths(editor)
    for part in reversed(binary.parts):
        if part[:1].isdigit() and "." in part:
            return part
    raise SystemExit(f"cannot read the Editor version from {binary}")


def installed_modules(editor):
    _, data = editor_paths(editor)
    engines = data / "PlaybackEngines"
    if sys.platform == "darwin" and not engines.is_dir():
        engines = data.parents[1] / "PlaybackEngines"
    return {p.name.lower() for p in engines.iterdir()} if engines.is_dir() else set()


def make_project(project, version):
    if project.exists():
        shutil.rmtree(project)
    (project / "Assets/Editor").mkdir(parents=True)
    (project / "Assets/Scripts").mkdir(parents=True)
    (project / "ProjectSettings").mkdir()
    (project / "Packages").mkdir()
    shutil.copytree(PACKAGE, project / "Packages/unity-cli-bridge")
    dependencies = {"com.akiojin.unity-cli-bridge": "file:unity-cli-bridge"}
    dependencies.update({f"com.unity.modules.{name}": "1.0.0" for name in MODULES})
    (project / "Packages/manifest.json").write_text(json.dumps({"dependencies": dependencies}, indent=2) + "\n")
    (project / "ProjectSettings/ProjectVersion.txt").write_text(f"m_EditorVersion: {version}\n")
    (project / "Assets/Editor/StripProbeBuild.cs").write_text(BUILD_SCRIPT, encoding="utf-8")
    (project / "Assets/Scripts/StripProbe.cs").write_text(PLAYER_SCRIPT, encoding="utf-8")
    # The package's link.xml template, copied into the project as its header
    # tells users to, plus the entry for the project's own tools.
    link = (PACKAGE / "RuntimeBridge/link.xml").read_text(encoding="utf-8")
    assert "</linker>" in link
    (project / "Assets/link.xml").write_text(link.replace("</linker>", LINK_XML_USER), encoding="utf-8")


def build(editor, project, target, backend, variant, output, logfile):
    binary, _ = editor_paths(editor)
    spec = VARIANTS[variant]
    command = [
        str(binary), "-batchmode", "-nographics", "-quit", "-projectPath", str(project),
        "-executeMethod", "StripProbeBuild.Build", "-logFile", str(logfile),
        "-probeTarget", TARGETS[target]["build_target"], "-probeBackend", backend,
        "-probeDevelopment", "1" if spec["development"] else "0",
        "-probeDefine", "1" if spec["define"] else "0",
        "-probeOutput", str(output / TARGETS[target]["exe"]),
    ]
    started = time.time()
    result = subprocess.run(command, capture_output=True)
    return result.returncode, round(time.time() - started)


def scan(root, markers):
    """Files under root containing each marker, as ASCII/UTF-8 or UTF-16LE."""
    hits = {marker.decode(): [] for marker in markers}
    count = 0
    for path in sorted(p for p in root.rglob("*") if p.is_file()):
        count += 1
        data = path.read_bytes()
        for marker in markers:
            if marker in data or marker.decode().encode("utf-16-le") in data:
                hits[marker.decode()].append(path.relative_to(root).as_posix())
    return count, hits


def inspect(output, backend, variant, logfile):
    """Returns (facts, failures) for one build output directory."""
    spec = VARIANTS[variant]
    failures = []
    backup = [p for p in output.iterdir() if p.is_dir() and "BackUpThisFolder" in p.name]
    burst = [p for p in output.iterdir() if p.is_dir() and "DoNotShip" in p.name]
    # Scan what ships: everything except Unity's "do not ship" side folders.
    not_shipped = {p.name for p in backup + burst}
    files = 0
    hits = {m.decode(): [] for m in BRIDGE_MARKERS + STAMP_MARKERS + [GUARDED_MARKER, ALWAYS_MARKER]}
    for entry in sorted(output.iterdir()):
        if entry.name in not_shipped:
            continue
        if entry.is_file():
            data = entry.read_bytes()
            files += 1
            for marker in hits:
                raw = marker.encode()
                if raw in data or marker.encode("utf-16-le") in data:
                    hits[marker].append(entry.name)
        else:
            count, sub = scan(entry, [m.encode() for m in hits])
            files += count
            for marker, paths in sub.items():
                hits[marker].extend(f"{entry.name}/{p}" for p in paths)

    managed = sorted(p.name for p in output.rglob("Managed/*.dll") if not_shipped.isdisjoint(p.parts))
    bridge_dll = "UnityCliBridge.RuntimeBridge.dll" in managed
    bridge_hits = sorted({p for m in BRIDGE_MARKERS for p in hits[m.decode()]})
    stamp_hits = sorted({p for m in STAMP_MARKERS for p in hits[m.decode()]})

    cpp = None
    if backend == "il2cpp":
        cpp_root = next((p / "il2cppOutput" for p in backup if (p / "il2cppOutput").is_dir()), None)
        if cpp_root is None:
            failures.append("IL2CPP generated C++ (il2cppOutput) not found")
        else:
            cpp_files = [p for p in cpp_root.rglob("*") if p.is_file()]
            named = sorted(p.name for p in cpp_files if "RuntimeBridge" in p.name)
            _, cpp_hits = scan(cpp_root, BRIDGE_MARKERS)
            cpp = {
                "files": len(cpp_files),
                "bridgeNamedFiles": named,
                "bridgeMarkerFiles": len({p for paths in cpp_hits.values() for p in paths}),
            }
            if not cpp_files:
                failures.append("il2cppOutput is empty")
            if bool(named or cpp["bridgeMarkerFiles"]) != spec["bridge"]:
                failures.append(f"il2cppOutput bridge presence != {spec['bridge']}")

    text = logfile.read_text(encoding="utf-8", errors="replace") if logfile.exists() else ""
    stamp_log = "INCLUDED" if "Runtime bridge INCLUDED" in text else (
        "NOT included" if "Runtime bridge NOT included" in text else "missing")

    if files == 0:
        failures.append("empty build output")
    # The scan must be able to see strings at all in this output.
    if not hits[ALWAYS_MARKER.decode()]:
        failures.append("control marker of unguarded game code not found: the scan proves nothing")
    if bool(bridge_hits) != spec["bridge"]:
        failures.append(f"bridge markers present={bool(bridge_hits)}, expected {spec['bridge']}: {bridge_hits[:5]}")
    if bool(stamp_hits) != spec["bridge"]:
        failures.append(f"stamp markers present={bool(stamp_hits)}, expected {spec['bridge']}: {stamp_hits[:5]}")
    if bool(hits[GUARDED_MARKER.decode()]) != spec["bridge"]:
        failures.append(f"guarded game code present != {spec['bridge']}")
    if backend == "mono" and bridge_dll != spec["bridge"]:
        failures.append(f"UnityCliBridge.RuntimeBridge.dll present={bridge_dll}, expected {spec['bridge']}")
    if stamp_log != ("INCLUDED" if spec["bridge"] else "NOT included"):
        failures.append(f"build log stamp line: {stamp_log}")

    facts = {
        "shippedFiles": files,
        "bridgeDll": bridge_dll if backend == "mono" else None,
        "sharedRuntimeDll": "UnityCliBridge.Runtime.dll" in managed if backend == "mono" else None,
        "bridgeMarkerFiles": bridge_hits,
        "stampMarkerFiles": stamp_hits,
        "guardedGameCode": bool(hits[GUARDED_MARKER.decode()]),
        "controlMarkerFiles": hits[ALWAYS_MARKER.decode()],
        "il2cppOutput": cpp,
        "buildLogStampLine": stamp_log,
        "managedAssemblies": [n for n in managed if n.startswith("UnityCliBridge") or n == "Assembly-CSharp.dll"],
    }
    return facts, failures


def listening_ports(pid):
    if os.name == "nt":
        out = subprocess.run(["netstat", "-ano", "-p", "TCP"], capture_output=True, text=True,
                             encoding="utf-8", errors="replace").stdout  # localized headers
        return sorted({line.split()[1] for line in out.splitlines()
                       if "LISTENING" in line and line.split()[-1] == str(pid)})
    out = subprocess.run(["lsof", "-nP", "-a", "-p", str(pid), "-iTCP", "-sTCP:LISTEN"],
                         capture_output=True, text=True).stdout
    return sorted({line.split()[-2] for line in out.splitlines()[1:]})


def is_player_connection(endpoint):
    port = endpoint.rsplit(":", 1)[-1]
    return port.isdigit() and 55000 <= int(port) <= 55511 and not endpoint.startswith("127.0.0.1:")


def lockfiles_for(pid):
    directory = Path.home() / ".unity-cli/players"
    return sorted(p.name for p in directory.glob("*.json") if p.stem == str(pid)) if directory.is_dir() else []


def run_player(output, target, variant, cli, project):
    """Start the built Player; returns (facts, failures)."""
    spec = VARIANTS[variant]
    failures = []
    player_log = output.parent / f"{output.name}-player.log"
    process = subprocess.Popen([str(output / TARGETS[target]["exe"]), "-logFile", str(player_log),
                                "-screen-fullscreen", "0", "-screen-width", "640", "-screen-height", "360"])
    facts = {"pid": process.pid}
    try:
        deadline = time.time() + 40
        started = False
        while time.time() < deadline and process.poll() is None:
            text = player_log.read_text(encoding="utf-8", errors="replace") if player_log.exists() else ""
            started = "[strip-probe] started" in text
            if started and (not spec["bridge"] or lockfiles_for(process.pid)):
                break
            time.sleep(1)
        if not started:
            failures.append("Player did not reach the first scene")
        if not spec["bridge"]:
            time.sleep(8)  # give a listener that should not exist time to appear
        text = player_log.read_text(encoding="utf-8", errors="replace") if player_log.exists() else ""
        # A Development Player always opens Unity's own PlayerConnection
        # (0.0.0.0:55000-55511, profiler/debugger); it is not the bridge.
        ports = listening_ports(process.pid)
        facts["unityPlayerConnection"] = [p for p in ports if is_player_connection(p)]
        facts["listening"] = [p for p in ports if not is_player_connection(p)]
        facts["lockfile"] = lockfiles_for(process.pid)
        facts["bridgeLogLines"] = [line.strip() for line in text.splitlines() if "[unity-cli]" in line][:5]
        facts["guardedCodeRan"] = "StripProbeDevOnlyConfig applied" in text
        if spec["bridge"]:
            if not facts["lockfile"]:
                failures.append("Development Player wrote no lockfile")
            if not any(port.startswith("127.0.0.1:") for port in facts["listening"]):
                failures.append(f"Development Player has no loopback listener: {facts['listening']}")
            if not facts["guardedCodeRan"]:
                failures.append("guarded UnityCliRuntime configuration did not run")
            if cli and not failures:
                env = dict(os.environ, UNITY_CLI_NO_AUTO_UPDATE="1")
                for key in ("UNITY_CLI_HOST", "UNITY_CLI_PORT", "UNITY_CLI_AUTH_TOKEN_FILE"):
                    env.pop(key, None)
                base = [str(cli), "--target", "player", "--project-path", str(project),
                        "--output", "json", "--timeout-ms", "10000"]
                echo = subprocess.run([*base, "tool", "call", "strip_probe_echo", "--json", '{"text":"hi"}'],
                                      env=env, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=30)
                facts["userTool"] = echo.stdout.strip()[:200]
                if echo.returncode or "echo:hi" not in echo.stdout:
                    failures.append(f"user Player tool failed: {echo.stdout.strip() or echo.stderr.strip()}")
                smoke = subprocess.run([sys.executable, str(ROOT / "scripts/e2e-player-runtime.py"),
                                        "--cli", str(cli), "--project-path", str(project)],
                                       env=env, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=120)
                facts["playerSmoke"] = (smoke.stdout.strip() or smoke.stderr.strip())[-300:]
                if smoke.returncode:
                    failures.append("e2e-player-runtime.py failed")
                else:
                    quit_at = time.time()
                    try:
                        process.wait(timeout=90)  # quit_player ends the smoke test
                        facts["secondsToExitAfterQuit"] = round(time.time() - quit_at, 1)
                    except subprocess.TimeoutExpired:
                        failures.append("Player did not exit within 90s of quit_player")
                    facts["lockfileAfterQuit"] = lockfiles_for(process.pid)
                    if facts["lockfileAfterQuit"]:
                        failures.append("lockfile left behind after quit_player")
        else:
            if facts["listening"]:
                failures.append(f"non-bridge Player is listening: {facts['listening']}")
            if facts["lockfile"]:
                failures.append("non-bridge Player wrote a lockfile")
            if facts["bridgeLogLines"]:
                failures.append(f"non-bridge Player logged bridge lines: {facts['bridgeLogLines']}")
            if facts["guardedCodeRan"]:
                failures.append("guarded code ran in a non-bridge Player")
    finally:
        if process.poll() is None:
            process.kill()
            try:
                process.wait(timeout=60)
            except subprocess.TimeoutExpired:
                failures.append("Player process did not exit after kill")
    return facts, failures


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--editor", action="append", required=True, help="Editor install directory (repeatable)")
    parser.add_argument("--work", type=Path, required=True, help="empty scratch directory for projects and builds")
    parser.add_argument("--backends", nargs="+", default=["mono", "il2cpp"], choices=["mono", "il2cpp"])
    parser.add_argument("--targets", nargs="+", default=["win64"], choices=sorted(TARGETS))
    parser.add_argument("--variants", nargs="+", default=list(VARIANTS), choices=list(VARIANTS))
    parser.add_argument("--reuse-project", action="store_true",
                        help="keep an existing project and results.json; rebuild only the selected rows")
    parser.add_argument("--run", action="store_true", help="start the built Players (host platform target only)")
    parser.add_argument("--cli", type=Path, help="unity-cli binary for the Development Player checks")
    args = parser.parse_args()

    args.work.mkdir(parents=True, exist_ok=True)
    rows = []
    results = args.work / "results.json"
    if args.reuse_project and results.exists():
        rows = json.loads(results.read_text())
    for editor in args.editor:
        version = editor_version(editor)
        modules = installed_modules(editor)
        base = args.work / version
        project = base / "project"
        if args.reuse_project and project.is_dir():
            log(f"{version}: reusing project")
        else:
            log(f"{version}: creating project")
            make_project(project, version)
        for target in args.targets:
            if TARGETS[target]["module"].lower() not in modules:
                rows = [r for r in rows if (r.get("editor"), r.get("target")) != (version, target)]
                rows.append({"editor": version, "target": target, "status": "SKIP",
                             "reason": f"{TARGETS[target]['module']} is not installed"})
                log(f"{version} {target}: SKIP (module not installed)")
                continue
            for backend in args.backends:
                for variant in args.variants:
                    name = f"{target}-{backend}-{variant}"
                    output = base / "builds" / name
                    if output.exists():
                        shutil.rmtree(output)
                    output.mkdir(parents=True)
                    logfile = base / f"{name}-build.log"
                    logfile.unlink(missing_ok=True)
                    started_at = datetime.datetime.now(datetime.timezone.utc).isoformat(timespec="seconds")
                    code, seconds = build(editor, project, target, backend, variant, output, logfile)
                    row = {"editor": version, "target": target, "backend": backend, "variant": variant,
                           "startedAt": started_at, "buildSeconds": seconds, "buildExit": code}
                    if code != 0:
                        row.update(status="FAIL", failures=[f"build exited {code}; see {logfile}"])
                    else:
                        facts, failures = inspect(output, backend, variant, logfile)
                        row.update(artifact=facts)
                        host_target = (target == "win64" and os.name == "nt") or \
                            (target == "linux64" and sys.platform.startswith("linux"))
                        if args.run and host_target and not failures:
                            run_facts, run_failures = run_player(output, target, variant, args.cli, project)
                            row.update(run=run_facts)
                            failures += run_failures
                        row.update(status="FAIL" if failures else "PASS", failures=failures)
                    rows = [r for r in rows if (r.get("editor"), r.get("target"), r.get("backend"), r.get("variant"))
                            != (version, target, backend, variant)]
                    rows.append(row)
                    log(f"{version} {name}: {row['status']} ({seconds}s) {row.get('failures') or ''}")
                    (args.work / "results.json").write_text(json.dumps(rows, indent=2) + "\n")
    (args.work / "results.json").write_text(json.dumps(rows, indent=2) + "\n")
    failed = [r for r in rows if r["status"] == "FAIL"]
    log(f"done: {sum(r['status'] == 'PASS' for r in rows)} pass, {len(failed)} fail, "
        f"{sum(r['status'] == 'SKIP' for r in rows)} skip")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
