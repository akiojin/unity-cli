using System.Collections;
using System;
using System.IO;
using System.Threading.Tasks;
using Newtonsoft.Json.Linq;
using NUnit.Framework;
using UnityCliBridge.Tests.Helpers;
using UnityEngine.TestTools;
using UnityCliBridge.Core;
using UnityCliBridge.Models;
using UnityCliBridge.Handlers;
using UnityEditor;
using UnityEngine;

namespace UnityCliBridge.Tests
{
    public class PlayerBuildHandlerTests
    {
        [Test]
        public void IosStampRequiresTheRuntimeAssemblyInTheExport()
        {
            var root = Path.Combine(Path.GetTempPath(), Guid.NewGuid().ToString("N"));
            var data = Path.Combine(root, "Data");
            Directory.CreateDirectory(data);
            try
            {
                var manifest = Path.Combine(data, "ScriptingAssemblies.json");
                File.WriteAllText(manifest, "{\"names\":[\"UnityCliBridge.Runtime.dll\"]}");
                Assert.Throws<InvalidOperationException>(() => PlayerBuildHandler.VerifyIosRuntime(root));
                Assert.DoesNotThrow(() => PlayerBuildHandler.VerifyIosRuntime(root, false));
                File.WriteAllText(manifest, "{\"names\":[\"UnityCliBridge.RuntimeBridge.dll\"]}");
                Assert.DoesNotThrow(() => PlayerBuildHandler.VerifyIosRuntime(root));
                Assert.Throws<InvalidOperationException>(() => PlayerBuildHandler.VerifyIosRuntime(root, false));
            }
            finally { Directory.Delete(root, true); }
        }

        [TestCase("assets/bin/Data/ScriptingAssemblies.json", true)]
        [TestCase("base/assets/bin/Data/ScriptingAssemblies.json", false)]
        public void AndroidManifestMustMatchBuildIntent(string path, bool included)
        {
            var output = Path.GetTempFileName();
            try
            {
                using (var stream = File.Create(output))
                using (var zip = new System.IO.Compression.ZipArchive(stream, System.IO.Compression.ZipArchiveMode.Create))
                using (var writer = new StreamWriter(zip.CreateEntry(path).Open()))
                    writer.Write(included ? "{\"names\":[\"UnityCliBridge.RuntimeBridge.dll\"]}" : "{\"names\":[\"UnityCliBridge.Runtime.dll\"]}");
                Assert.DoesNotThrow(() => PlayerBuildHandler.VerifyAndroidRuntime(output, included));
                Assert.Throws<InvalidOperationException>(() => PlayerBuildHandler.VerifyAndroidRuntime(output, !included));
            }
            finally { File.Delete(output); }
        }

        [TestCase("Unity-iPhone")]
        [TestCase("2D_URP")]
        [TestCase("Sample Game")]
        public void RecognizesExportedAppScheme(string name)
        {
            var root = Path.Combine(Path.GetTempPath(), Guid.NewGuid().ToString("N"));
            var project = Path.Combine(root, name + ".xcodeproj");
            var schemes = Path.Combine(project, "xcshareddata/xcschemes");
            Directory.CreateDirectory(schemes);
            try
            {
                File.WriteAllText(Path.Combine(project, "project.pbxproj"), "");
                Assert.Throws<InvalidOperationException>(() => PlayerBuildHandler.IosScheme(root));
                File.WriteAllText(Path.Combine(schemes, name + ".xcscheme"), "");
                Assert.AreEqual(name, PlayerBuildHandler.IosScheme(root));
            }
            finally { Directory.Delete(root, true); }
        }

        [Test]
        public void IosRequiresAnAppAndValidXcodeExport()
        {
            var folder = Path.Combine(Path.GetFullPath(Application.dataPath + "/.."), Guid.NewGuid().ToString("N"));
            var app = Path.Combine(folder, "Game.app");
            Assert.AreEqual(app, PlayerBuildHandler.ValidateOutput(app, BuildTarget.iOS));
            Assert.Throws<ArgumentException>(() => PlayerBuildHandler.ValidateOutput(folder, BuildTarget.iOS));
            Assert.Throws<InvalidOperationException>(() => PlayerBuildHandler.SignIos(folder, app, ""));
        }

        [TestCase(".apk")]
        [TestCase(".aab")]
        public void AndroidRequiresPackageOutput(string extension)
        {
            var folder = Path.Combine(Path.GetFullPath(Application.dataPath + "/.."), Guid.NewGuid().ToString("N"));
            var output = Path.Combine(folder, "Game" + extension);
            Assert.AreEqual(output, PlayerBuildHandler.ValidateOutput(output, BuildTarget.Android));
            Assert.Throws<ArgumentException>(() => PlayerBuildHandler.ValidateOutput(output + ".app", BuildTarget.Android));
        }

        [TestCase("{}")]
        [TestCase("{\"target\":\"StandaloneOSX\",\"scenes\":[],\"outputPath\":\"/build/Game.app\"}")]
        [TestCase("{\"target\":\"Android\",\"scenes\":[\"Assets/X.unity\"],\"outputPath\":\"/build/Game.app\"}")]
        [TestCase("{\"target\":\"StandaloneOSX\",\"scenes\":[1],\"outputPath\":\"/build/Game.app\"}")]
        [TestCase("{\"target\":\"StandaloneOSX\",\"scenes\":[\"Assets/X.unity\"],\"outputPath\":\"/build/Game.app\",\"development\":\"true\"}")]
        public void Start_RejectsMalformedParameters(string parameters)
        {
            var response = JObject.Parse(PlayerBuildHandler.Start(new Command
            {
                Id = "invalid", Type = "build_player", Parameters = JObject.Parse(parameters)
            }));
            Assert.AreEqual("INVALID_BUILD_PARAMETERS", (string)response["code"]);
        }

        // Issue #578: a background Editor does not pump delayCall, so an accepted
        // build stayed queued forever and every later command got BUILD_BUSY.
        [UnityTest]
        public IEnumerator AcceptedBuild_StartsFromEditorUpdateNotDelayCall()
        {
            var delayCallBefore = EditorApplication.delayCall;
            var runs = 0;
            PlayerBuildHandler.ScheduleOnNextUpdate(() => runs++);
            Assert.AreEqual(delayCallBefore, EditorApplication.delayCall,
                "Background Editors must not depend on an inspector delayCall");
            Assert.AreEqual(0, runs, "The accepting command must return before the build blocks the main thread");
            for (var frame = 0; frame < 10 && runs == 0; frame++) yield return null;
            Assert.AreEqual(1, runs);
            yield return null;
            yield return null;
            Assert.AreEqual(1, runs, "The build must start exactly once");
        }

        [UnityTest]
        public IEnumerator Status_CanRespondOnBackgroundThreadWithoutUnityApi() => TaskTestUtility.Await(async () =>
        {
            PlayerBuildHandler.Initialize();
            var response = await Task.Run(() => PlayerBuildHandler.Status(new Command
            {
                Id = "background", Type = "get_build_status", Parameters = new JObject { ["buildId"] = "missing" }
            }));
            var json = JObject.Parse(response);
            Assert.AreEqual("background", (string)json["id"]);
            Assert.AreEqual("BUILD_NOT_FOUND", (string)json["code"]);
        });

        [Test]
        public void Output_RequiresDedicatedDirectoryAndNeverOverwrites()
        {
            var directory = Path.GetFullPath(Path.Combine(Application.dataPath, "../.unity/player-build-tests", Guid.NewGuid().ToString("N")));
            var path = Path.Combine(directory, "Player.app");
            Assert.AreEqual(path, PlayerBuildHandler.ValidateOutput(path, BuildTarget.StandaloneOSX));
            Assert.False(Directory.Exists(directory), "Validation must not create output folders");
            Directory.CreateDirectory(directory);
            try
            {
                Assert.AreEqual(path, PlayerBuildHandler.ValidateOutput(path, BuildTarget.StandaloneOSX));
                File.WriteAllText(Path.Combine(directory, "keep.txt"), "existing data");
                Assert.Throws<ArgumentException>(() => PlayerBuildHandler.ValidateOutput(path, BuildTarget.StandaloneOSX));
                Assert.AreEqual("existing data", File.ReadAllText(Path.Combine(directory, "keep.txt")));
            }
            finally { Directory.Delete(directory, true); }
        }

        [TestCase("relative/Player.app")]
        [TestCase("/Player.exe")]
        public void Output_RejectsRelativeOrWrongExtension(string path)
        {
            Assert.Throws<ArgumentException>(() => PlayerBuildHandler.ValidateOutput(path, BuildTarget.StandaloneOSX));
        }

        [Test]
        public void Output_RejectsProjectAssets()
        {
            Assert.Throws<ArgumentException>(() => PlayerBuildHandler.ValidateOutput(
                Path.Combine(Application.dataPath, "GeneratedBuild", "Player.app"), BuildTarget.StandaloneOSX));
        }

        [UnityTest]
        public IEnumerator Start_RequiresExplicitParameters() => TaskTestUtility.Await(async () =>
        {
            var response = JObject.Parse(await BridgeCommandRouter.Handle(new Command
            {
                Id = "start", Type = "build_player", Parameters = new JObject()
            }));
            Assert.AreEqual("error", (string)response["status"]);
            Assert.AreEqual("INVALID_BUILD_PARAMETERS", (string)response["code"]);
        });

        [UnityTest]
        public IEnumerator Status_UnknownBuildIsNotSuccess() => TaskTestUtility.Await(async () =>
        {
            var response = JObject.Parse(await BridgeCommandRouter.Handle(new Command
            {
                Id = "status", Type = "get_build_status",
                Parameters = new JObject { ["buildId"] = "missing-build" }
            }));
            Assert.AreEqual("status", (string)response["id"]);
            Assert.AreEqual("error", (string)response["status"]);
            Assert.AreEqual("BUILD_NOT_FOUND", (string)response["code"]);
        });

        private static JObject Send(string type, string buildId) =>
            JObject.Parse(PlayerBuildHandler.TryHandleBackground(new Command
            {
                Id = type, Type = type, Parameters = new JObject { ["buildId"] = buildId }
            }, out var response) ? response : "{}");

        // Issue #578 follow-up: a queued build used to have no way out but an
        // Editor restart. cancel_build frees the bridge without one.
        [Test]
        public void Cancel_QueuedBuildNeverStartsAndFreesTheBridge()
        {
            var id = "cancel-queued-" + Guid.NewGuid().ToString("N");
            var output = Path.Combine(Path.GetTempPath(), id, "Player.exe");
            PlayerBuildHandler.Enqueue(id, "StandaloneWindows64", new[] { "Assets/Scenes/SampleScene.unity" }, output);
            try
            {
                Assert.AreEqual("BUILD_BUSY", (string)Send("ping", id)["code"], "a queued build blocks other commands");

                var cancelled = Send("cancel_build", id);
                Assert.AreEqual("success", (string)cancelled["status"], cancelled.ToString());
                Assert.AreEqual("cancelled", (string)cancelled["result"]["state"]);

                Assert.IsFalse(PlayerBuildHandler.TryHandleBackground(
                    new Command { Id = "next", Type = "ping" }, out _), "the bridge accepts commands again");
                var status = Send("get_build_status", id);
                Assert.AreEqual("error", (string)status["status"]);
                Assert.AreEqual("BUILD_CANCELLED", (string)status["code"]);
                Assert.AreEqual("cancelled", (string)status["details"]["state"]);

                // The deferred start still fires on the next update; it must do nothing.
                PlayerBuildHandler.Run(id, new BuildPlayerOptions
                {
                    scenes = new[] { "Assets/Scenes/SampleScene.unity" },
                    target = BuildTarget.StandaloneWindows64, locationPathName = output
                });
                Assert.AreEqual("cancelled", (string)Send("get_build_status", id)["details"]["state"]);
                Assert.IsFalse(Directory.Exists(Path.GetDirectoryName(output)), "no build output is created");

                // Cancelling again is harmless and reports the same final state.
                Assert.AreEqual("cancelled", (string)Send("cancel_build", id)["result"]["state"]);
            }
            finally
            {
                Send("cancel_build", id);
            }
        }

        [UnityTest]
        public IEnumerator Cancel_CanRespondOnBackgroundThreadWithoutUnityApi() => TaskTestUtility.Await(async () =>
        {
            var response = JObject.Parse(await Task.Run(() => PlayerBuildHandler.Cancel(new Command
            {
                Id = "background", Type = "cancel_build", Parameters = new JObject { ["buildId"] = "missing" }
            })));
            Assert.AreEqual("background", (string)response["id"]);
            Assert.AreEqual("BUILD_NOT_FOUND", (string)response["code"]);
        });

        [Test]
        public void Cancel_RequiresKnownBuildId()
        {
            var missing = JObject.Parse(PlayerBuildHandler.Cancel(new Command
            {
                Id = "c", Type = "cancel_build", Parameters = new JObject { ["buildId"] = "missing-build" }
            }));
            Assert.AreEqual("BUILD_NOT_FOUND", (string)missing["code"]);
            var invalid = JObject.Parse(PlayerBuildHandler.Cancel(new Command
            {
                Id = "c", Type = "cancel_build", Parameters = new JObject()
            }));
            Assert.AreEqual("INVALID_BUILD_PARAMETERS", (string)invalid["code"]);
        }

        [Test]
        public void CancellationCallbacks_DoNotFailBuildsWithoutACancelRequest()
        {
            Assert.IsFalse(PlayerBuildHandler.IsCancelRequested);
            Assert.DoesNotThrow(() => global::UnityCliBridge.PlayerBuildCancellation.ThrowIfCancelled());
        }
    }
}
