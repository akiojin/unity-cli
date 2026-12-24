"""Real macOS/Windows Editor compatibility matrix; artifacts and failed fixtures are retained."""
import argparse
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import re
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
VERSIONS = ("2022.3.62f3", "6000.0.84f1", "6000.3.25f1", "6000.4.11f1",
            "6000.5.3f1", "6000.6.3f1", "6000.7.0a2", "6000.7.0b2")
WINDOWS_VERSIONS = ("6000.3.28f1", "6000.6.8f1", "7000.0.0a16")


def editor_layout(editor):
    if editor.name.lower() == "unity.exe":
        version, data = editor.parents[1].name, editor.parent / "Data"
    else:
        version, data = editor.parents[3].name, editor.parent.parent
    if not re.fullmatch(r"\d+\.\d+\.\d+[abfp]\d+", version):
        raise ValueError("Expected Hub Editor path containing version: " + str(editor))
    return version, data


def default_editors():
    if sys.platform == "win32":
        hub = Path(os.environ.get("ProgramFiles", "C:/Program Files")) / "Unity/Hub/Editor"
        return [hub / version / "Editor/Unity.exe" for version in WINDOWS_VERSIONS]
    return [Path(f"/Applications/Unity/Hub/Editor/{v}/Unity.app/Contents/MacOS/Unity") for v in VERSIONS]


def runtime_environment(output, unity_cli):
    env = dict(os.environ, UNITY_CLI_TOOLS_ROOT=str(output / 'tools'),
               UNITY_CLI_EDITORS_DIR=str(output / 'editors'),
               UNITY_CLI_NO_AUTO_UPDATE='1', UNITY_CLI=str(unity_cli))
    env.pop('UNITY_CLI_AUTH_TOKEN_FILE', None)
    if sys.platform == 'win32':
        env['PYTHONUTF8'] = '1'
        # Hold both reservations while choosing distinct loopback endpoints.
        # A later bind race fails closed in the owned daemon's startup check.
        with socket.socket() as unityd, socket.socket() as lspd:
            unityd.bind(('127.0.0.1', 0))
            lspd.bind(('127.0.0.1', 0))
            env['UNITY_CLI_UNITYD_PORT'] = str(unityd.getsockname()[1])
            env['UNITY_CLI_LSPD_PORT'] = str(lspd.getsockname()[1])
    return env


def listener_pids(port):
    if sys.platform == "win32":
        result = subprocess.run(["netstat.exe", "-ano", "-p", "TCP"], check=True,
                                capture_output=True, text=True, errors="replace", timeout=10)
        return {int(parts[4]) for line in result.stdout.splitlines()
                if len(parts := line.split()) == 5 and parts[0] == "TCP"
                and parts[1].rsplit(":", 1)[-1] == str(port) and parts[3] == "LISTENING"}
    result = subprocess.run(["lsof", "-nP", f"-iTCP:{port}", "-sTCP:LISTEN", "-t"],
                            capture_output=True, text=True, timeout=5)
    if result.returncode not in (0, 1):
        raise RuntimeError("Could not inspect listener ownership: " + result.stderr)
    return {int(pid) for pid in result.stdout.split()}


def package_manifest(version, catalog, modules):
    deps = {"com.akiojin.unity-cli-bridge": "file:unity-cli-bridge"}
    for name in ("com.unity.visualeffectgraph", "com.unity.render-pipelines.universal",
                 "com.unity.ugui", "com.unity.test-framework", "com.unity.timeline"):
        selected = catalog.get(name, {}).get("version")
        if not selected:
            raise ValueError("Editor package catalog missing " + name)
        deps[name] = selected
    legacy = version.startswith("2022.")
    deps.update({"com.unity.addressables": "1.22.3" if legacy else "2.9.1",
                 "com.unity.inputsystem": "1.14.2" if legacy else "1.19.0",
                 "com.unity.recorder": "4.0.3" if legacy else "5.1.6",
                 "com.unity.ai.navigation": "1.1.5" if legacy else "2.0.13"})
    # Unity 7's minimum package versions exceed the verified Unity 6 pins.
    if version.startswith('7000.'):
        for name in ('com.unity.addressables', 'com.unity.inputsystem',
                     'com.unity.recorder', 'com.unity.ai.navigation'):
            selected = catalog.get(name, {}).get('version')
            if not selected:
                raise ValueError('Editor package catalog missing ' + name)
            deps[name] = selected
    deps.update({name: "1.0.0" for name in modules if name.startswith("com.unity.modules.")})
    return {"dependencies": deps, "testables": ["com.akiojin.unity-cli-bridge"]}


def ready(value):
    return (isinstance(value, dict) and not value.get("error")
            and value.get("success") is not False
            and value.get("isCompiling") is False and value.get("isUpdating") is False
            and value.get("errorCount", 0) == 0)


def matching_ping(value):
    check = value.get("versionCheck", {})
    return (check.get("status") == "match" and bool(check.get("cliVersion"))
            and check.get("cliVersion") == check.get("bridgeVersion"))


def editor_runtime(mono, corelib=None):
    if mono.get('state') == 'completed':
        if mono.get('value') is True:
            return 'Mono'
        if (mono.get('value') is False and corelib and corelib.get('state') == 'completed'
                and corelib.get('value') == 'System.Private.CoreLib'):
            return 'CoreCLR'
    raise ValueError('Could not prove Editor runtime')


def all_passed(results):
    return bool(results) and all(row.get("status") == "PASS" for row in results)


def result_status(results):
    if all_passed(results):
        return 'PASS'
    if results and all(row.get('status') in ('PASS', 'UNSUPPORTED') for row in results):
        return 'UNSUPPORTED'
    return 'FAIL'


def step_status(name, command, returncode, started_at=0):
    if returncode == 0:
        return 'PASS'
    if name == 'player-build' and returncode == 2 and '--project-path' in command:
        project = Path(command[command.index('--project-path') + 1])
        for summary in project.glob('.unity/player-build-e2e/*/summary.json'):
            if summary.stat().st_mtime < started_at:
                continue
            try:
                data = json.loads(summary.read_text())
                response = json.loads((summary.parent / 'build-status.json').read_text())
            except (OSError, ValueError):
                continue
            if (data.get('status') == 'UNSUPPORTED' and data.get('failed') == 0
                    and response.get('code') == 'BUILD_MODULE_MISSING'):
                return 'UNSUPPORTED'
    return 'FAIL'


DEFAULT_SUITES = ("input", "timeline", "vfx", "eval", "hot-reload", "reload",
                  "bake", "player-build", "video-formats", "animation-curves",
                  "input-actions-persistence", "reference", "all-tools")
REAL_HOT_RELOAD_SUITES = ("hot-reload-apply", "hot-reload-apply-x64")


def requires_gui(suites):
    return bool(suites and "perf" in suites.split(","))


def prepare_perf_fixture(project):
    # This copied cache belongs to the source Editor's URP version. Let the target
    # Editor regenerate it as a new project, without its existing-project upgrade dialog.
    (project / "ProjectSettings/URPProjectSettings.asset").unlink(missing_ok=True)
    (project / ".unity").mkdir(exist_ok=True)
    (project / ".unity/perf-owned-project").write_text("Created by e2e-matrix.py\n")


def extended_suites(editor, args, project, destination):
    cli, port = str(args.unity_cli), str(args.port)
    script = lambda name: str(ROOT / 'scripts' / name)
    windows_module = editor_layout(editor)[1] / 'PlaybackEngines/WindowsStandaloneSupport'
    windows = ['python3', script('e2e-player-build.py'), '--cli', cli,
               '--target', 'StandaloneWindows64']
    if windows_module.is_dir():
        windows += ['--port', str(args.port + 2), '--project-path', str(destination / 'windows/project'),
                    '--unity', str(editor), '--launch', '--isolated-project']
    else:
        # Module absence is checked by a real Bridge request without another import.
        windows += ['--port', port, '--project-path', str(project)]
    return {
        'bake': [['python3', script('e2e-bake.py'), '--unity-cli', cli, '--port', port,
                  '--project-root', str(project)]],
        'player-build': [
            ['python3', script('e2e-player-build.py'), '--cli', cli, '--port', port,
             '--project-path', str(project)],
            windows],
        'video-formats': [['bash', script('e2e-video-formats.sh'), '--unity-cli', cli,
                          '--port', port, '--artifact-dir', str(destination / 'video')]],
        'animation-curves': [['bash', script('e2e-animation-curves.sh'), '--unity-cli', cli,
                             '--port', port, '--project-root', str(project)]],
        'input-actions-persistence': [['python3', script('e2e-input-actions-persistence.py'),
                                      '--unity-cli', cli, '--unity-path', str(editor),
                                      '--port', str(args.port + 1), '--project-path',
                                      str(destination / 'persistence/project')]],
        'reference': [
            ['bash', script('e2e-reference-fetch.sh'), '--cli', cli, '--port', port,
             '--artifacts', str(destination / 'reference-fetch')],
            ['bash', script('e2e-reference-resolution.sh'), '--cli', cli, '--port', port,
             '--project-root', str(project), '--artifacts', str(destination / 'reference-resolution')]],
    }


def hot_reload_apply_suites(editor, version, args, destination):
    """Real method replacement, each in its own isolated Editor with the optional backend installed.

    Empty without --fsr-path. The x64 suite exists only when an x64 build of this version is
    available, so an absent Editor is never recorded as a skipped or passing suite."""
    if not args.fsr_path:
        return {}

    def command(name, unity, arch=None):
        result = ["env", "UNITY_PATH=" + str(unity), "bash", str(ROOT / "scripts/e2e-hot-reload-batch-host.sh"),
                  "--port", str(args.port + 1), "--expect", "supported", "--fsr-path", str(args.fsr_path),
                  "--artifacts", str(destination / name)]
        return result + (["--require-arch", arch] if arch else [])

    suites = {"hot-reload-apply": command("hot-reload-apply", editor)}
    if args.x64_editor_root:
        x64 = Path(args.x64_editor_root) / version / "Unity.app/Contents/MacOS/Unity"
        if x64.is_file():
            suites["hot-reload-apply-x64"] = command("hot-reload-apply-x64", x64, "X64")
    return suites


def selected_suites(requested, real):
    if not requested:
        return list(DEFAULT_SUITES) + list(real)
    names = requested.split(",")
    for name in names:
        if name in REAL_HOT_RELOAD_SUITES and name not in real:
            raise ValueError(name + " needs --fsr-path" + (" and an x64 Editor under --x64-editor-root" if name.endswith("x64") else ""))
    return names


def prepare(editor, destination):
    version, data = editor_layout(editor)
    resources = data / "Resources/PackageManager"
    catalog = json.loads((resources / "Editor/manifest.json").read_text())["packages"]
    project = destination / "project"
    project.mkdir()
    source = ROOT / "UnityCliBridge"
    for name in ("Assets", "ProjectSettings"):
        shutil.copytree(source / name, project / name, ignore=shutil.ignore_patterns("Generated"))
    (project / "Assets/Editor").mkdir(exist_ok=True)
    shutil.copy2(ROOT / "tests/fixtures/hot-reload/HotReloadProbe.cs", project / "Assets/HotReloadProbe.cs")
    shutil.copy2(ROOT / "tests/fixtures/hot-reload/HotReloadE2EFixture.cs", project / "Assets/Editor/HotReloadE2EFixture.cs")
    (project / "Packages").mkdir()
    shutil.copytree(source / "Packages/unity-cli-bridge", project / "Packages/unity-cli-bridge")
    modules = [p.name for p in (resources / "BuiltInPackages").iterdir() if p.is_dir()]
    manifest = package_manifest(version, catalog, modules)
    (project / "Packages/manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    (project / "ProjectSettings/ProjectVersion.txt").write_text("m_EditorVersion: " + version + "\n")
    return version, project, manifest


def stop_owned(process):
    if process is not None and process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=20)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait(timeout=10)


def run_suite(command, env, stream, timeout):
    command = list(command)
    if command[0] == "python3":
        command[0] = sys.executable
    if sys.platform == "win32" and command[0] == "bash":
        # PATH may resolve Windows' WSL launcher instead of Git Bash.
        command[0] = str(Path(os.environ.get("ProgramFiles", "C:/Program Files")) / "Git/bin/bash.exe")
        env = dict(env, BASH_ENV=str(ROOT / "scripts/e2e-shell-windows.sh"))
    process = subprocess.Popen(command, env=env, stdout=stream, stderr=subprocess.STDOUT,
                               start_new_session=True)
    try:
        return process.wait(timeout=timeout)
    finally:
        if process.poll() is None:
            # Shell suites spawn CLI children. Stop their owned process group too.
            if sys.platform == "win32":
                subprocess.run(["taskkill.exe", "/PID", str(process.pid), "/T", "/F"],
                               stdout=subprocess.DEVNULL, stderr=subprocess.STDOUT, timeout=15)
                process.wait(timeout=5)
            else:
                os.killpg(process.pid, signal.SIGTERM)
                try:
                    process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    os.killpg(process.pid, signal.SIGKILL)
                    process.wait(timeout=5)


def run_editor(editor, args, output, base_env):
    destination = Path(tempfile.mkdtemp(prefix=editor_layout(editor)[0] + "-", dir=output))
    row = {"editor": str(editor), "status": "FAIL", "suites": [], "artifacts": str(destination),
           "started_at": datetime.now(timezone.utc).isoformat()}
    host = None
    try:
        version, project, manifest = prepare(editor, destination)
        row.update(version=version, packages=manifest["dependencies"])
        if requires_gui(args.suites):
            prepare_perf_fixture(project)
        env = dict(base_env, UNITY_PROJECT_ROOT=str(project), UNITY_CLI_PORT=str(args.port),
                   UNITY_CLI_ALLOW_BATCH_HOST="1", UNITY_CLI_PORT_OVERRIDE=str(args.port),
                   UNITY_CLI_BATCH_HOST_SHUTDOWN_FILE=str(destination / "stop"))
        with socket.socket() as probe:
            probe.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
            probe.bind(("127.0.0.1", args.port))
        log = destination / "editor.log"
        command = [str(editor)] + ([] if requires_gui(args.suites) else ["-batchmode"]) + ["-projectPath", str(project),
                   "-executeMethod", "UnityCliBridge.TestScenes.UnityCliInputBatchHost.Run",
                   "-logFile", str(log)]
        row["launch"] = command
        host = subprocess.Popen(command, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.STDOUT)
        row["pid"] = host.pid
        # Unity rewrites this same private file across domain reloads. Direct eval
        # calls need not rescan unrelated Editors (and run tasklist on Windows).
        env['UNITY_CLI_AUTH_TOKEN_FILE'] = str(Path(env['UNITY_CLI_EDITORS_DIR']) / f'{host.pid}.json')
        cli = [str(args.unity_cli), "--host", "127.0.0.1", "--port", str(args.port),
               "--timeout-ms", "10000", "--output", "json"]

        def raw(tool, payload):
            result = subprocess.run(cli + ["raw", tool, "--json", json.dumps(payload)],
                                    env=env, text=True, capture_output=True, timeout=20)
            if result.returncode:
                raise RuntimeError(result.stdout + result.stderr)
            return json.loads(result.stdout)["data"]

        deadline = time.monotonic() + args.startup_timeout
        last_error = "Editor not ready"
        while time.monotonic() < deadline:
            if host.poll() is not None:
                raise RuntimeError("Editor exited during import; see " + str(log))
            if log.exists():
                text = log.read_text(errors="replace")
                if re.search(r"\berror CS\d+:|Project has invalid dependencies:", text):
                    raise RuntimeError("Compilation or package resolution failed; see " + str(log))
            try:
                if listener_pids(args.port) == {host.pid}:
                    state = raw("get_compilation_state", {})
                    if ready(state):
                        row["compilation"] = state
                        row["editor_info"] = raw("get_editor_info", {})
                        actual = row["editor_info"]["unity"]["unityVersion"]
                        if actual != version:
                            raise ValueError(f"Wrong Editor: {actual} != {version}")
                        break
            except (RuntimeError, subprocess.TimeoutExpired, json.JSONDecodeError) as error:
                last_error = str(error)
            time.sleep(2)
        else:
            raise RuntimeError("Startup timeout: " + last_error)
        lock = json.loads((project / "Packages/packages-lock.json").read_text())["dependencies"]
        row["resolved_vfx"] = lock["com.unity.visualeffectgraph"]["version"]
        if row["resolved_vfx"] != manifest["dependencies"]["com.unity.visualeffectgraph"]:
            raise RuntimeError("Resolved VFX version differs from Editor catalog")
        row["suites"].append({"name": "compile", "status": "PASS"})
        ping = subprocess.run(cli + ["system", "ping"], env=env, text=True,
                              capture_output=True, timeout=20, check=True)
        row["ping"] = json.loads(ping.stdout)["data"]
        if not matching_ping(row["ping"]):
            raise RuntimeError("CLI/Bridge version mismatch: " + json.dumps(row["ping"]))
        runtime = raw("eval_csharp", {"code": "Type.GetType(\"Mono.Runtime\") != null", "mode": "expression"})
        row["runtime_probe"] = runtime
        corelib = None
        if runtime.get('value') is False:
            corelib = raw('eval_csharp', {'code': 'typeof(object).Assembly.GetName().Name', 'mode': 'expression'})
            row['corelib_probe'] = corelib
        row['runtime'] = editor_runtime(runtime, corelib)
        suites = {
            "perf": ["python3", str(ROOT / "scripts/bench-editor-ops.py"), "--unity-cli", str(args.unity_cli),
                     "--port", str(args.port), "--project", str(project), "--focus", args.perf_focus,
                     "--out", str(destination / "perf.json")],
            "perf-eval": ["python3", str(ROOT / "scripts/bench-eval.py"), "--unity-cli", str(args.unity_cli),
                          "--port", str(args.port), "--require-frontmost", "--activate",
                          "--budget", "editor_eval_windows" if sys.platform == "win32" else "editor_eval",
                          "--history", str(ROOT / ".unity/perf/editor-ops-history.jsonl"),
                          "--out", str(destination / "perf-eval.json")],
            "input": ["bash", str(ROOT / "scripts/e2e-input-tools.sh"), "--unity-cli", str(args.unity_cli), "--port", str(args.port)],
            "timeline": ["python3", str(ROOT / "scripts/e2e-timeline.py"), "--unity-cli", str(args.unity_cli), "--port", str(args.port)],
            "vfx": ["bash", str(ROOT / "scripts/e2e-vfx.sh"), "--unity-cli", str(args.unity_cli), "--port", str(args.port), "--project", str(project), "--artifacts", str(destination / "vfx")],
            "eval": ["python3", str(ROOT / "scripts/e2e-eval.py"), "--unity-cli", str(args.unity_cli), "--port", str(args.port)],
            "reload": ["python3", str(ROOT / "scripts/e2e-test-domain-reload.py"), "--cli", str(args.unity_cli), "--port", str(args.port), "--output", str(destination / "reload.json")],
            "hot-reload": ["python3", str(ROOT / "scripts/e2e-hot-reload.py"), "--unity-cli", str(args.unity_cli), "--port", str(args.port), "--project", str(project), "--expect", "missing"],
            "all-tools": ["bash", str(ROOT / "scripts/e2e-all-tools.sh"), "--unity-cli", str(args.unity_cli), "--port", str(args.port), "--skip-quit"],
        }
        real = hot_reload_apply_suites(editor, version, args, destination)
        suites.update(real)
        suites = {name: [command] for name, command in suites.items()}
        suites.update(extended_suites(editor, args, project, destination))
        suites['prefab-tests'] = [
            [str(args.unity_cli), '--host', '127.0.0.1', '--port', str(args.port),
             'test', '--project-path', str(project), '--mode', 'editmode', '--filter', fixture,
             '--report', 'nunit', '--output', str(destination / (fixture + '.xml'))]
            for fixture in ('PrefabWorkflowHandlerTests', 'ObjectIdentityTests')]
        selected = selected_suites(args.suites, real)
        if "perf" in selected:
            selected.insert(selected.index("perf") + 1, "perf-eval")
        for name, folder in [('input-actions-persistence', 'persistence'), ('player-build', 'windows')]:
            if name in selected:
                if folder == 'windows' and '--launch' not in suites[name][1]:
                    continue
                isolated = destination / folder
                isolated.mkdir()
                prepare(editor, isolated)
        for name in selected:
            if name == "compile":
                continue
            suite_log = destination / (name + ".log")
            print(version, name, str(suite_log), flush=True)
            result = {"name": name, "command": suites[name], "log": str(suite_log), "status": "FAIL"}
            result['steps'] = []
            row["suites"].append(result)
            with suite_log.open("w") as stream:
                returncode = 0
                for command in suites[name]:
                    started_at = time.time()
                    returncode = run_suite(command, env, stream, args.suite_timeout)
                    status = step_status(name, command, returncode, started_at)
                    result['steps'].append({'command': command, 'returncode': returncode,
                                            'status': status})
                    if status == 'FAIL':
                        break
            result.update(returncode=returncode, status=result_status(result['steps']))
            if result['status'] == 'FAIL':
                raise RuntimeError(name + " failed; see " + str(suite_log))
            # Suites mutate scenes. Persist the owned fixture before the next suite's
            # clean-scene precondition; never apply this to a user's open project.
            # EditMode fixtures may deliberately leave a new, unsaved scene.
            if name not in ("all-tools", "prefab-tests"):
                saved = raw("save_scene", {})
                if saved.get("error") or saved.get("success") is False:
                    raise RuntimeError("Could not save isolated suite fixture: " + json.dumps(saved))
        row["status"] = result_status(row["suites"])
    except Exception as error:
        row["error"] = str(error)
        print("FAIL", str(editor), str(error), flush=True)
    finally:
        stop_owned(host)
        row["finished_at"] = datetime.now(timezone.utc).isoformat()
        (destination / "result.json").write_text(json.dumps(row, indent=2) + "\n")
    return row


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--editor", type=Path, action="append", help="Hub Unity executable; repeat to select multiple Editors")
    parser.add_argument("--unity-cli", type=Path, default=ROOT / ("target/debug/unity-cli.exe" if sys.platform == "win32" else "target/debug/unity-cli"))
    parser.add_argument("--lsp-root", type=Path, help="Directory containing built csharp-lsp/<platform>/server; not needed for --suites perf")
    parser.add_argument("--output", type=Path, help="New evidence directory (must not exist)")
    parser.add_argument("--port", type=int, default=6508)
    parser.add_argument("--startup-timeout", type=int, default=900)
    parser.add_argument("--suite-timeout", type=int, default=1800)
    parser.add_argument("--fsr-path", type=Path, default=os.environ.get("UNITY_CLI_FSR_PATH"),
                        help="Unmodified FastScriptReload 1.8.0 Assets directory; adds the real hot-reload-apply suites")
    parser.add_argument("--x64-editor-root", type=Path, default=os.environ.get("UNITY_CLI_X64_EDITOR_ROOT"),
                        help="Directory holding <version>/Unity.app x64 Editors; adds hot-reload-apply-x64 where present")
    parser.add_argument("--suites", help="Focused comma-separated suites; omitted runs the complete matrix")
    parser.add_argument("--perf-focus", choices=["frontmost", "background", "both"], default="both",
                        help="Focus conditions for the GUI perf suite; release acceptance requires both")
    args = parser.parse_args()
    args.unity_cli = args.unity_cli.resolve()
    editors = args.editor or default_editors()
    if not args.unity_cli.is_file() or any(not p.is_file() for p in editors):
        parser.error("Build the CLI and install every selected Editor first")
    needs_lsp = args.suites != "perf"
    if needs_lsp and (args.lsp_root is None or not (args.lsp_root / "csharp-lsp").is_dir()):
        parser.error("--lsp-root must contain a built csharp-lsp directory")
    if args.fsr_path and not (args.fsr_path / "package.json").is_file():
        parser.error("--fsr-path must be the FastScriptReload Assets directory containing package.json")
    allowed = {"compile", "perf", "prefab-tests", *DEFAULT_SUITES, *REAL_HOT_RELOAD_SUITES}
    if args.suites and not set(args.suites.split(",")) <= allowed:
        parser.error("Unknown suite; choose from " + ",".join(sorted(allowed)))
    output = args.output.resolve() if args.output else Path(tempfile.mkdtemp(prefix="unity-cli-matrix-"))
    if args.output:
        output.mkdir(parents=True, exist_ok=False)
    print("Evidence:", output, flush=True)
    tools = output / "tools"
    if needs_lsp:
        shutil.copytree(args.lsp_root / "csharp-lsp", tools / "csharp-lsp")
    else:
        tools.mkdir()
    (output / 'editors').mkdir()
    env = runtime_environment(output, args.unity_cli)
    report = {"started_at": datetime.now(timezone.utc).isoformat(), "full_matrix": not bool(args.suites), "editors": []}
    if sys.platform == 'win32':
        report['daemon_ports'] = {name: int(env[name]) for name in ('UNITY_CLI_UNITYD_PORT', 'UNITY_CLI_LSPD_PORT')}
    daemon = None
    lsp_daemon = None
    try:
        with (output / "unityd.log").open("w") as log, (output / "lspd.log").open("w") as lsp_log:
            daemon = subprocess.Popen([str(args.unity_cli), "unityd", "serve"], env=env, stdout=log, stderr=subprocess.STDOUT)
            if needs_lsp:
                lsp_daemon = subprocess.Popen([str(args.unity_cli), "lspd", "serve"], env=env, stdout=lsp_log, stderr=subprocess.STDOUT)
            time.sleep(1)
            if daemon.poll() is not None or (lsp_daemon is not None and lsp_daemon.poll() is not None):
                raise RuntimeError("Owned unityd/lspd failed to start")
            for editor in editors:
                report["editors"].append(run_editor(editor.resolve(), args, output, env))
                (output / "matrix.json").write_text(json.dumps(report, indent=2) + "\n")
    finally:
        stop_owned(lsp_daemon)
        stop_owned(daemon)
    report["status"] = result_status(report["editors"])
    (output / "matrix.json").write_text(json.dumps(report, indent=2) + "\n")
    return 0 if report["status"] in ('PASS', 'UNSUPPORTED') else 1


if __name__ == "__main__":
    raise SystemExit(main())
