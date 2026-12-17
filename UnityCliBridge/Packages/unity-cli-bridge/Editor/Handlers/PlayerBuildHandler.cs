using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using Newtonsoft.Json;
using Newtonsoft.Json.Linq;
using UnityEditor;
using UnityEditor.Build.Reporting;
using UnityEditor.SceneManagement;
using UnityEngine;
using UnityCliBridge.Models;

namespace UnityCliBridge.Handlers
{
    // Unity API access is confined to Initialize, Start and Run (Editor main thread).
    // The TCP reader only sees cloned JSON under Gate and never calls Response helpers.
    [InitializeOnLoad]
    internal static class PlayerBuildHandler
    {
        private static readonly object Gate = new object();
        private static readonly Dictionary<string, JObject> Jobs = new Dictionary<string, JObject>();
        private static string activeId;
        private static string cancelRequestedId;
        private static readonly string Journal;

        static PlayerBuildHandler()
        {
            Journal = Path.GetFullPath(Path.Combine(Application.dataPath, "../.unity/player-build-last.json"));
            try
            {
                if (File.Exists(Journal))
                {
                    var job = JObject.Parse(File.ReadAllText(Journal));
                    if ((string)job["state"] == "queued" || (string)job["state"] == "running")
                    {
                        job["state"] = "interrupted";
                        job["error"] = "Editor restarted or assemblies reloaded before build completion.";
                        job["code"] = "BUILD_INTERRUPTED";
                        job["errors"] = new JArray((string)job["error"]);
                    }
                    Jobs[(string)job["buildId"]] = job;
                }
            }
            catch (Exception ex) { Debug.LogWarning("Cannot restore Player build status: " + ex.Message); }
        }

        internal static void Initialize() { } // Prime on the main thread before accepting TCP commands.

        internal static bool TryHandleBackground(Command command, out string response)
        {
            if (string.Equals(command.Type, "get_build_status", StringComparison.OrdinalIgnoreCase))
            {
                response = Status(command);
                return true;
            }
            if (string.Equals(command.Type, "cancel_build", StringComparison.OrdinalIgnoreCase))
            {
                response = Cancel(command);
                return true;
            }
            lock (Gate)
            {
                if (activeId != null)
                {
                    response = Error(command.Id, "BUILD_BUSY", "A Player build is queued or running.");
                    return true;
                }
            }
            response = null;
            return false;
        }

        internal static string Status(Command command)
        {
            var id = command.Parameters?["buildId"];
            if (id?.Type != JTokenType.String || string.IsNullOrWhiteSpace((string)id))
                return Error(command.Id, "INVALID_BUILD_PARAMETERS", "buildId is required.");
            JObject snapshot;
            lock (Gate)
            {
                if (!Jobs.TryGetValue((string)id, out var job))
                    return Error(command.Id, "BUILD_NOT_FOUND", "Unknown buildId (only recent builds are retained).");
                snapshot = (JObject)job.DeepClone();
            }
            if ((string)snapshot["state"] == "running" || (string)snapshot["state"] == "queued")
                snapshot["durationSeconds"] = (DateTime.UtcNow - snapshot["startedAt"].Value<DateTime>()).TotalSeconds;
            if ((string)snapshot["state"] == "failed" || (string)snapshot["state"] == "interrupted" || (string)snapshot["state"] == "cancelled")
                return Error(command.Id, (string)snapshot["code"] ?? "BUILD_FAILED", (string)snapshot["error"] ?? "Player build failed.", snapshot);
            return Success(command.Id, snapshot);
        }

        // Runs on the TCP reader thread, like Status: the main thread is blocked inside
        // BuildPipeline.BuildPlayer while a build runs, so nothing here touches Unity APIs.
        // A queued build is cancelled outright. Unity has no API to abort a running build
        // from outside, so a running build is only flagged; PlayerBuildCancellation fails
        // it from the next build callback Unity invokes.
        internal static string Cancel(Command command)
        {
            var id = command.Parameters?["buildId"];
            if (id?.Type != JTokenType.String || string.IsNullOrWhiteSpace((string)id))
                return Error(command.Id, "INVALID_BUILD_PARAMETERS", "buildId is required.");
            JObject snapshot;
            lock (Gate)
            {
                if (!Jobs.TryGetValue((string)id, out var job))
                    return Error(command.Id, "BUILD_NOT_FOUND", "Unknown buildId (only recent builds are retained).");
                snapshot = (JObject)job.DeepClone();
                var state = (string)snapshot["state"];
                if (state == "queued")
                {
                    MarkCancelled(snapshot, "Cancelled before the build started.");
                    // Persist before releasing the build slot so a newly accepted
                    // build cannot be overwritten in the journal by this one.
                    try { Persist(snapshot); }
                    catch (Exception ex) { snapshot["warnings"] = new JArray("Build status was not persisted: " + ex.Message); }
                    Jobs[(string)id] = snapshot;
                    if (activeId == (string)id) activeId = null;
                }
                else if (state == "running")
                {
                    cancelRequestedId = (string)id;
                    snapshot["cancelRequested"] = true;
                    Jobs[(string)id] = snapshot;
                }
            }
            if ((string)snapshot["state"] == "running")
                snapshot["durationSeconds"] = (DateTime.UtcNow - snapshot["startedAt"].Value<DateTime>()).TotalSeconds;
            return Success(command.Id, snapshot);
        }

        /// <summary>True while the running build has been asked to stop (any thread).</summary>
        internal static bool IsCancelRequested
        {
            get { lock (Gate) return cancelRequestedId != null && cancelRequestedId == activeId; }
        }

        private static void MarkCancelled(JObject job, string message)
        {
            job["state"] = "cancelled";
            job["code"] = "BUILD_CANCELLED";
            job["error"] = message;
            job["errors"] = new JArray(message);
            job["durationSeconds"] = (DateTime.UtcNow - job["startedAt"].Value<DateTime>()).TotalSeconds;
        }

        internal static string Start(Command command)
        {
            var p = command.Parameters;
            if (p?["target"]?.Type != JTokenType.String || p["outputPath"]?.Type != JTokenType.String ||
                !(p["scenes"] is JArray scenes) || scenes.Count == 0 || scenes.Any(s => s.Type != JTokenType.String) ||
                (p["development"] != null && p["development"].Type != JTokenType.Boolean))
                return Error(command.Id, "INVALID_BUILD_PARAMETERS", "Explicit target, nonempty scenes, outputPath and optional boolean development are required.");
            if (!Enum.TryParse((string)p["target"], out BuildTarget target) ||
                (target != BuildTarget.StandaloneWindows64 && target != BuildTarget.StandaloneOSX && target != BuildTarget.iOS && target != BuildTarget.Android))
                return Error(command.Id, "INVALID_BUILD_PARAMETERS", "Supported targets: StandaloneWindows64, StandaloneOSX, iOS, Android.");
            if (target == BuildTarget.Android && !IsAndroidPackage((string)p["outputPath"]))
                return Error(command.Id, "INVALID_BUILD_PARAMETERS", "Android requires an .apk or .aab output.");
            if (TryHandleBackground(command, out var busy)) return busy;
            if (EditorApplication.isCompiling || EditorUtility.scriptCompilationFailed)
                return Error(command.Id, "BUILD_COMPILATION_ERROR", "Scripts are compiling or have compilation errors.");
            if (EditorApplication.isPlayingOrWillChangePlaymode || EditorApplication.isUpdating || BuildPipeline.isBuildingPlayer)
                return Error(command.Id, "BUILD_EDITOR_BUSY", "Exit Play Mode and wait for imports/builds before building.");
            if (target == BuildTarget.iOS && Application.platform != RuntimePlatform.OSXEditor)
                return Error(command.Id, "BUILD_MODULE_MISSING", "Signed iOS builds require macOS, Xcode and iOS Build Support.");
            if (!BuildPipeline.IsBuildTargetSupported(BuildPipeline.GetBuildTargetGroup(target), target))
                return Error(command.Id, "BUILD_MODULE_MISSING", "Install the selected platform build module for this Editor.");
            if (EditorUserBuildSettings.activeBuildTarget != target)
                return Error(command.Id, "BUILD_TARGET_MISMATCH", "Select the requested active build target explicitly before building; this tool does not switch targets.");
            for (var i = 0; i < EditorSceneManager.sceneCount; i++)
                if (EditorSceneManager.GetSceneAt(i).isDirty)
                    return Error(command.Id, "BUILD_UNSAVED_SCENES", "Save dirty scenes explicitly before building.");
            var paths = scenes.Values<string>().ToArray();
            if (paths.Any(s => string.IsNullOrWhiteSpace(s) || !s.StartsWith("Assets/", StringComparison.Ordinal) ||
                s.Contains("..") || !s.EndsWith(".unity", StringComparison.OrdinalIgnoreCase) ||
                AssetDatabase.LoadAssetAtPath<SceneAsset>(s) == null))
                return Error(command.Id, "INVALID_BUILD_SCENES", "Every scene must be an existing saved Assets/*.unity scene.");
            string output;
            try { output = ValidateOutput((string)p["outputPath"], target); }
            catch (Exception ex) { return Error(command.Id, "INVALID_OUTPUT_PATH", ex.Message); }
            var id = Guid.NewGuid().ToString("N");
            JObject snapshot;
            try { snapshot = Enqueue(id, target.ToString(), paths, output); }
            catch (Exception ex) { return Error(command.Id, "BUILD_STATUS_IO_ERROR", ex.Message); }
            var options = new BuildPlayerOptions
            {
                scenes = paths, target = target, locationPathName = output,
                options = BuildOptions.DetailedBuildReport | ((bool?)p["development"] == true ? BuildOptions.Development : BuildOptions.None)
            };
            ScheduleOnNextUpdate(() => Run(id, options));
            return Success(command.Id, (JObject)snapshot.DeepClone());
        }

        // Records an accepted build as the active queued job. Throws when the
        // status journal cannot be written; the job is then dropped again.
        internal static JObject Enqueue(string id, string target, string[] paths, string output)
        {
            var snapshot = new JObject
            {
                ["buildId"] = id, ["state"] = "queued", ["target"] = target,
                ["scenes"] = new JArray(paths), ["outputPath"] = output,
                ["startedAt"] = DateTime.UtcNow, ["durationSeconds"] = 0,
                ["reportResult"] = null, ["totalErrors"] = null, ["totalWarnings"] = null,
                ["changedProjectSettings"] = new JArray(),
                ["artifacts"] = new JArray(), ["errors"] = new JArray(), ["warnings"] = new JArray()
            };
            lock (Gate)
            {
                // Keep a bounded session history; only the latest build survives restart.
                if (Jobs.Count >= 16) Jobs.Remove(Jobs.Keys.First());
                Jobs[id] = snapshot;
                activeId = id;
            }
            try { Persist(snapshot); }
            catch (Exception)
            {
                lock (Gate) { Jobs.Remove(id); activeId = null; }
                throw;
            }
            return snapshot;
        }

        // update keeps ticking while the Editor is in the background; delayCall is
        // not pumped there, which left an accepted build queued forever (Issue #578).
        internal static void ScheduleOnNextUpdate(Action action) =>
            UnityCliBridge.Helpers.EditorUpdateScheduler.OnNextUpdate(action);

        private static bool IsAndroidPackage(string path) =>
            path.EndsWith(".apk", StringComparison.OrdinalIgnoreCase) ||
            path.EndsWith(".aab", StringComparison.OrdinalIgnoreCase);

        internal static string ValidateOutput(string path, BuildTarget target)
        {
            if (string.IsNullOrWhiteSpace(path) || !Path.IsPathRooted(path))
                throw new ArgumentException("outputPath must be an absolute executable/app path.");
            var output = Path.GetFullPath(path);
            var extension = target == BuildTarget.StandaloneWindows64 ? ".exe" : ".app";
            if (target == BuildTarget.Android)
            {
                if (!IsAndroidPackage(output))
                    throw new ArgumentException("Android outputPath must end in .apk or .aab.");
            }
            else if (!output.EndsWith(extension, StringComparison.OrdinalIgnoreCase))
                throw new ArgumentException("outputPath must end in " + extension);
            var parent = Path.GetDirectoryName(output);
            if (File.Exists(output) || Directory.Exists(output) || File.Exists(parent) ||
                (Directory.Exists(parent) && Directory.EnumerateFileSystemEntries(parent).Any()))
                throw new ArgumentException("Use a new or empty dedicated output directory; existing output is never overwritten.");
            var project = Path.GetFullPath(Path.Combine(Application.dataPath, ".."));
            foreach (var protectedFolder in new[] { "Assets", "Packages", "ProjectSettings", "Library" })
            {
                var root = Path.Combine(project, protectedFolder) + Path.DirectorySeparatorChar;
                if (output.StartsWith(root, StringComparison.OrdinalIgnoreCase))
                    throw new ArgumentException("Build output cannot be inside " + protectedFolder);
            }
            for (var cursor = parent; !string.IsNullOrEmpty(cursor); cursor = Path.GetDirectoryName(cursor))
                if (Directory.Exists(cursor) && (File.GetAttributes(cursor) & FileAttributes.ReparsePoint) != 0)
                    throw new ArgumentException("Output directory ancestors must not be symbolic links.");
            return output;
        }

        private static void RunAppleTool(string directory, string executable, string arguments)
        {
            var info = new System.Diagnostics.ProcessStartInfo(executable, arguments)
            {
                WorkingDirectory = directory, UseShellExecute = false,
                RedirectStandardOutput = true, RedirectStandardError = true
            };
            using (var process = System.Diagnostics.Process.Start(info))
            {
                process.BeginOutputReadLine();
                process.BeginErrorReadLine();
                while (!process.WaitForExit(500))
                {
                    if (!IsCancelRequested) continue;
                    process.Kill();
                    process.WaitForExit();
                    throw new OperationCanceledException();
                }
                if (process.ExitCode != 0)
                    throw new InvalidOperationException($"{executable} exited with {process.ExitCode}. Check Xcode, the Team ID, signing and provisioning in {directory}.");
            }
        }

        internal static void VerifyIosRuntime(string export, bool expected = true)
        {
            var manifest = Path.Combine(export, "Data", "ScriptingAssemblies.json");
            if (!File.Exists(manifest)) throw new InvalidOperationException("Missing iOS ScriptingAssemblies.json.");
            VerifyRuntimeManifest(File.ReadAllText(manifest), expected);
        }

        internal static void VerifyAndroidRuntime(string output, bool expected)
        {
            using (var zip = System.IO.Compression.ZipFile.OpenRead(output))
            {
                var entry = zip.GetEntry("assets/bin/Data/ScriptingAssemblies.json")
                    ?? zip.GetEntry("base/assets/bin/Data/ScriptingAssemblies.json");
                if (entry == null) throw new InvalidOperationException("Missing Android ScriptingAssemblies.json.");
                using (var reader = new StreamReader(entry.Open()))
                    VerifyRuntimeManifest(reader.ReadToEnd(), expected);
            }
        }

        private static void VerifyRuntimeManifest(string json, bool expected)
        {
            if (!(JObject.Parse(json)["names"] is JArray names))
                throw new InvalidOperationException("Invalid Player assembly manifest.");
            if (names.Values<string>().Contains("UnityCliBridge.RuntimeBridge.dll") != expected)
                throw new InvalidOperationException(expected
                    ? "The Player lacks the runtime bridge assembly. Check the Development Build and UNITY_CLI_RUNTIME settings."
                    : "Unexpected runtime bridge assembly in a Player without Development Build and opt-in.");
        }

        internal static string IosScheme(string export)
        {
            // Unity 6 exports Unity-iPhone. Unity 7 uses the product name.
            var projects = Directory.Exists(export)
                ? Directory.GetDirectories(export, "*.xcodeproj")
                : Array.Empty<string>();
            if (projects.Length != 1 || !File.Exists(Path.Combine(projects[0], "project.pbxproj")))
                throw new InvalidOperationException("Expected one exported Xcode project.");
            var name = Path.GetFileNameWithoutExtension(projects[0]);
            if (string.IsNullOrWhiteSpace(name) || name.IndexOfAny(new[] { '"', '\\', '\n', '\r' }) >= 0 ||
                !File.Exists(Path.Combine(projects[0], "xcshareddata/xcschemes", name + ".xcscheme")))
                throw new InvalidOperationException("Expected a matching shared Xcode scheme.");
            return name;
        }

        internal static void SignIos(string export, string output, string team)
        {
            var scheme = IosScheme(export);
            if (string.IsNullOrEmpty(team) || !System.Text.RegularExpressions.Regex.IsMatch(team, @"\A[A-Za-z0-9]+\z"))
                throw new InvalidOperationException("Set the Apple Developer Team ID in iOS Player Settings.");
            RunAppleTool(export, "/usr/bin/xcodebuild",
                $"-project \"./{scheme}.xcodeproj\" -scheme \"{scheme}\" -configuration Release -sdk iphoneos " +
                "-destination generic/platform=iOS -derivedDataPath Derived -allowProvisioningUpdates " +
                "DEVELOPMENT_TEAM=" + team + " CODE_SIGN_STYLE=Automatic build");
            var products = Path.Combine(export, "Derived/Build/Products/Release-iphoneos");
            var app = Directory.GetDirectories(products, "*.app").Single();
            if (!File.Exists(Path.Combine(app, "embedded.mobileprovision")) ||
                !File.Exists(Path.Combine(app, "Info.plist")))
                throw new InvalidOperationException("The iOS app is missing its provisioning profile or Info.plist.");
            RunAppleTool(app, "/usr/bin/codesign", "--verify --deep --strict .");
            Directory.Move(app, output);
        }

        internal static void Run(string id, BuildPlayerOptions options)
        {
            JObject job;
            lock (Gate)
            {
                // cancel_build may have cancelled the build while it was still queued.
                if (!Jobs.TryGetValue(id, out var queued) || (string)queued["state"] != "queued" || activeId != id) return;
                job = (JObject)queued.DeepClone(); job["state"] = "running"; Jobs[id] = job;
            }
            var start = DateTime.UtcNow;
            var settingsBefore = new Dictionary<string, string>();
            try
            {
                settingsBefore = CaptureProjectSettings();
                Persist(job);
                if (EditorUserBuildSettings.activeBuildTarget != options.target || EditorApplication.isCompiling ||
                    EditorUtility.scriptCompilationFailed || EditorApplication.isPlayingOrWillChangePlaymode)
                    throw new InvalidOperationException("Editor build target or compilation/play state changed after accepting the build.");
                ValidateOutput(options.locationPathName, options.target);
                Directory.CreateDirectory(Path.GetDirectoryName(options.locationPathName));
                // A write probe fails before entering Unity's build pipeline on unwritable paths.
                var probe = Path.Combine(Path.GetDirectoryName(options.locationPathName), ".unity-cli-write-" + id);
                using (File.Create(probe)) { }
                File.Delete(probe);
                var ios = options.target == BuildTarget.iOS;
                var output = options.locationPathName;
                JObject record = null;
                void Capture(JObject stamp) => record = stamp;
                var android = options.target == BuildTarget.Android;
                var previousBundle = android && EditorUserBuildSettings.buildAppBundle;
                var previousExport = android && EditorUserBuildSettings.exportAsGoogleAndroidProject;
                if (ios) options.locationPathName = Path.Combine(Path.GetDirectoryName(output), "Xcode");
                if (ios || android) RuntimeBuildStamp.DeviceStampCreated += Capture;
                BuildReport report;
                try
                {
                    if (android)
                    {
                        EditorUserBuildSettings.exportAsGoogleAndroidProject = false;
                        EditorUserBuildSettings.buildAppBundle = output.EndsWith(".aab", StringComparison.OrdinalIgnoreCase);
                    }
#if UNITY_7000_0_OR_NEWER
                    var namedTarget = UnityEditor.Build.NamedBuildTarget.FromBuildTargetGroup(BuildPipeline.GetBuildTargetGroup(options.target));
                    options.extraScriptingDefines = RuntimeBuildStamp.PlayerDefines(
                        PlayerSettings.GetScriptingDefineSymbols(namedTarget), options.options, options.extraScriptingDefines);
#endif
                    report = BuildPipeline.BuildPlayer(options);
                }
                finally
                {
                    if (ios || android)
                    {
                        RuntimeBuildStamp.DeviceStampCreated -= Capture;
                        RuntimeBuildStamp.DeleteStamp();
                    }
                    if (android)
                    {
                        EditorUserBuildSettings.buildAppBundle = previousBundle;
                        EditorUserBuildSettings.exportAsGoogleAndroidProject = previousExport;
                    }
                }
                if (report == null) throw new InvalidOperationException("Unity returned no BuildReport.");
                job = (JObject)job.DeepClone();
                job["reportResult"] = report.summary.result.ToString();
                job["totalErrors"] = report.summary.totalErrors;
                job["totalWarnings"] = report.summary.totalWarnings;
                job["durationSeconds"] = report.summary.totalTime.TotalSeconds;
                job["outputPath"] = ios ? output : report.summary.outputPath;
                job["errors"] = new JArray(report.steps.SelectMany(s => s.messages)
                    .Where(m => m.type == LogType.Error || m.type == LogType.Exception || m.type == LogType.Assert).Select(m => m.content));
                job["warnings"] = new JArray(report.steps.SelectMany(s => s.messages).Where(m => m.type == LogType.Warning).Select(m => m.content));
                var artifacts = report.GetFiles().Select(f => Path.GetFullPath(f.path)).Distinct().ToArray();
                job["artifacts"] = new JArray(artifacts);
                var exists = options.target == BuildTarget.StandaloneWindows64
                    ? File.Exists(options.locationPathName) && Directory.Exists(Path.Combine(Path.GetDirectoryName(options.locationPathName), Path.GetFileNameWithoutExtension(options.locationPathName) + "_Data"))
                    : Directory.Exists(Path.Combine(options.locationPathName, "Contents/Resources/Data"));
                if (report.summary.result != BuildResult.Succeeded || report.summary.totalErrors != 0)
                    throw new InvalidOperationException("BuildReport result: " + report.summary.result);
                if (ios)
                {
                    if (IsCancelRequested) throw new OperationCanceledException();
                    if (record == null && RuntimeBuildStamp.IncludesRuntime(
                        PlayerSettings.GetScriptingDefineSymbols(UnityEditor.Build.NamedBuildTarget.iOS), options.options))
                        throw new InvalidOperationException("Missing iOS runtime build stamp.");
                    VerifyIosRuntime(options.locationPathName, record != null);
                    SignIos(options.locationPathName, output, PlayerSettings.iOS.appleDeveloperTeamID);
                    job["artifacts"] = new JArray(Path.Combine(output, "Info.plist"), Path.Combine(output, "embedded.mobileprovision"));
                    job["durationSeconds"] = (DateTime.UtcNow - start).TotalSeconds;
                    RuntimeBuildStamp.PublishDeviceBuild(record);
                }
                else if (android)
                {
                    if (IsCancelRequested) throw new OperationCanceledException();
                    if (!File.Exists(output) || new FileInfo(output).Length == 0)
                        throw new InvalidOperationException("Missing Android package.");
                    if (record == null && RuntimeBuildStamp.IncludesRuntime(
                        PlayerSettings.GetScriptingDefineSymbols(UnityEditor.Build.NamedBuildTarget.Android), options.options))
                        throw new InvalidOperationException("Missing Android runtime build stamp.");
                    VerifyAndroidRuntime(output, record != null);
                    job["artifacts"] = new JArray(output);
                    RuntimeBuildStamp.PublishDeviceBuild(record);
                }
                else if (!exists || artifacts.Length == 0 || artifacts.Any(f => !File.Exists(f)))
                    throw new InvalidOperationException("BuildReport succeeded but required artifacts are missing.");
                job["state"] = "succeeded";
            }
            catch (Exception ex)
            {
                job = (JObject)job.DeepClone();
                job["state"] = "failed"; job["code"] = "BUILD_FAILED"; job["error"] = ex.Message;
                if (job["errors"] is JArray errors && errors.Count == 0) errors.Add(ex.Message);
                if ((string)job["reportResult"] == null) job["durationSeconds"] = (DateTime.UtcNow - start).TotalSeconds;
                if (IsCancelRequested)
                {
                    var duration = job["durationSeconds"];
                    MarkCancelled(job, "Cancelled while the build was running.");
                    job["durationSeconds"] = duration;
                }
            }
            try
            {
                var settingsAfter = CaptureProjectSettings();
                job["changedProjectSettings"] = new JArray(settingsBefore.Keys.Union(settingsAfter.Keys)
                    .Where(path => !settingsBefore.TryGetValue(path, out var before) ||
                        !settingsAfter.TryGetValue(path, out var after) || before != after).OrderBy(path => path));
                Persist(job);
            }
            catch (Exception ex)
            {
                job["state"] = "failed"; job["code"] = "BUILD_STATUS_IO_ERROR"; job["error"] = ex.Message;
            }
            lock (Gate)
            {
                // A cancel request that arrived too late leaves the finished build as it is.
                if (cancelRequestedId == id)
                {
                    if ((string)job["state"] != "cancelled") job["cancelRequested"] = true;
                    cancelRequestedId = null;
                }
                Jobs[id] = job; activeId = null;
            }
        }

        private static void Persist(JObject job)
        {
            Directory.CreateDirectory(Path.GetDirectoryName(Journal));
            var temp = Journal + ".tmp";
            File.WriteAllText(temp, job.ToString(Formatting.None));
            if (File.Exists(Journal)) File.Replace(temp, Journal, null);
            else File.Move(temp, Journal);
        }

        private static Dictionary<string, string> CaptureProjectSettings()
        {
            var root = Path.GetFullPath(Path.Combine(Application.dataPath, "../ProjectSettings"));
            using (var sha = SHA256.Create())
                return Directory.GetFiles(root).ToDictionary(path => "ProjectSettings/" + Path.GetFileName(path),
                    path => Convert.ToBase64String(sha.ComputeHash(File.ReadAllBytes(path))));
        }

        private static string Success(string id, JObject result) =>
            new JObject { ["id"] = id, ["status"] = "success", ["result"] = result }.ToString(Formatting.None);

        private static string Error(string id, string code, string message, JObject details = null) =>
            new JObject { ["id"] = id, ["status"] = "error", ["code"] = code, ["error"] = message, ["details"] = details }.ToString(Formatting.None);
    }
}
