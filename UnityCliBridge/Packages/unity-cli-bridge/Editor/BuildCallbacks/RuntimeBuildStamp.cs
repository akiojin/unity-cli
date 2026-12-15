using System;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using UnityCliBridge.Core;
using Newtonsoft.Json.Linq;
using UnityEditor;
using UnityEditor.Build;
using UnityEditor.Build.Reporting;
using UnityEditor.UnityLinker;
using UnityEditor.PackageManager;
using UnityEngine;

namespace UnityCliBridge
{
    internal sealed class RuntimeBuildStamp : BuildPlayerProcessor, IPreprocessBuildWithReport, IPostprocessBuildWithReport, IUnityLinkerProcessor
    {
        private const string StampPath = "Assets/Resources/UnityCliBridge/RuntimeStamp.json";
        private const string RuntimeDefine = "UNITY_CLI_RUNTIME";
        private const string DevelopmentPlayer = "UNITY_CLI_DEVELOPMENT_PLAYER";

        // Unity 7 no longer emits DEVELOPMENT_BUILD. Supply the replacement
        // before assembly selection, without changing the project's symbols.
        internal static string[] PlayerDefines(string defines, BuildOptions options, string[] extra)
        {
            var result = (extra ?? Array.Empty<string>()).Where(d => d != DevelopmentPlayer).ToList();
            if (IncludesRuntime(defines, options)) result.Add(DevelopmentPlayer);
            return result.ToArray();
        }

        public override int callbackOrder => 0;

        public override void PrepareForBuild(BuildPlayerContext context)
        {
            var build = context.BuildPlayerOptions;
            var target = NamedBuildTarget.FromBuildTargetGroup(BuildPipeline.GetBuildTargetGroup(build.target));
            if (target == NamedBuildTarget.Standalone && build.subtarget == (int)StandaloneBuildSubtarget.Server)
                target = NamedBuildTarget.Server;
            var defines = PlayerSettings.GetScriptingDefineSymbols(target);
            var marked = (build.extraScriptingDefines ?? Array.Empty<string>()).Contains(DevelopmentPlayer);
            if (Array.Exists(defines.Split(';'), d => d.Trim() == DevelopmentPlayer) ||
                (marked && !IncludesRuntime(defines, build.options)))
                throw new BuildFailedException($"{DevelopmentPlayer} is reserved for opted-in Development builds. Do not persist it in Player Settings.");
#if UNITY_7000_0_OR_NEWER
            if (!marked && IncludesRuntime(defines, build.options))
                throw new BuildFailedException($"Unity 7 requires {DevelopmentPlayer} in extraScriptingDefines for this Development build. Use build_player or pass it for this build only.");
#endif
        }

        // The device build pipeline subscribes only during its synchronous build.
        internal static event Action<JObject> DeviceStampCreated;

        internal static string CreateCredential(BuildTarget platform)
        {
            if (platform != BuildTarget.iOS && platform != BuildTarget.Android) return null;
            var bytes = new byte[32];
            using (var rng = RandomNumberGenerator.Create()) rng.GetBytes(bytes);
            return Convert.ToBase64String(bytes);
        }

        internal static void PublishDeviceBuild(JObject record)
        {
            if (record == null) return;
            var directory = Environment.GetEnvironmentVariable("UNITY_CLI_BUILDS_DIR");
            if (string.IsNullOrWhiteSpace(directory))
                directory = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), ".unity-cli", "builds");
            var key = (string)record["package"] + "\n" + (string)record["projectPath"];
            if ((string)record["platform"] == "android") key = "android\n" + key;
            using (var hash = SHA256.Create())
            {
                var name = BitConverter.ToString(hash.ComputeHash(Encoding.UTF8.GetBytes(key))).Replace("-", "");
                Directory.CreateDirectory(directory);
                record["builtAt"] = DateTime.UtcNow.ToString("O");
                EditorLockfile.WritePrivateFile(Path.Combine(directory, name + ".json"), record.ToString());
            }
        }

        // A project without its own Player tools may have no direct managed
        // references to the bridge. Package link.xml files need explicit registration.
        public string GenerateAdditionalLinkXmlFile(BuildReport report, UnityLinkerBuildPipelineData data)
        {
            if ((report.summary.platform != BuildTarget.iOS && report.summary.platform != BuildTarget.Android) ||
                !IncludesRuntime(PlayerSettings.GetScriptingDefineSymbols(NamedBuildTarget.FromBuildTargetGroup(report.summary.platformGroup)), report.summary.options))
                return null;
            var package = UnityEditor.PackageManager.PackageInfo.FindForAssembly(typeof(RuntimeBuildStamp).Assembly);
            return Path.Combine(package.resolvedPath, "RuntimeBridge", "link.xml");
        }

        public void OnPreprocessBuild(BuildReport report)
        {
            var summary = report.summary;
            var target = NamedBuildTarget.FromBuildTargetGroup(summary.platformGroup);
            if (summary.platformGroup == BuildTargetGroup.Standalone &&
                summary.GetSubtarget<StandaloneBuildSubtarget>() == StandaloneBuildSubtarget.Server)
            {
                target = NamedBuildTarget.Server;
            }

            var defines = PlayerSettings.GetScriptingDefineSymbols(target);
            if (!IncludesRuntime(defines, summary.options))
            {
                DeleteStamp();
                Debug.Log($"[unity-cli] Runtime bridge NOT included in this build ({summary.platform}).");
                return;
            }

            var package = UnityEditor.PackageManager.PackageInfo.FindForAssembly(typeof(RuntimeBuildStamp).Assembly);
            var stamp = new JObject
            {
                ["bridgeVersion"] = package?.version ?? "",
                ["projectPath"] = Path.GetDirectoryName(Application.dataPath)
            };

            var credential = CreateCredential(summary.platform);
            if (credential != null)
            {
                stamp["authToken"] = credential;
                stamp["configuredPort"] = 6400;
                var record = (JObject)stamp.DeepClone();
                record["platform"] = summary.platform == BuildTarget.Android ? "android" : "ios";
                record["package"] = PlayerSettings.GetApplicationIdentifier(target);
                record["unityVersion"] = Application.unityVersion;
                record["applicationVersion"] = PlayerSettings.bundleVersion ?? "";
                record["productName"] = PlayerSettings.productName ?? "";
                DeviceStampCreated?.Invoke(record);
            }
            Directory.CreateDirectory(Path.GetDirectoryName(StampPath));
            EditorLockfile.WritePrivateFile(StampPath, stamp.ToString());
            AssetDatabase.ImportAsset(StampPath, ImportAssetOptions.ForceSynchronousImport);
            Debug.Log($"[unity-cli] Runtime bridge INCLUDED in this build ({summary.platform}).");
        }

        public void OnPostprocessBuild(BuildReport report)
        {
            DeleteStamp();
        }

        // Mirrors the RuntimeBridge asmdef constraints: the assembly is compiled
        // into a Player only with the define and in a Development Build, so the
        // stamp must not ship in any other build either (Issue #581).
        internal static bool IncludesRuntime(string defines, BuildOptions options)
        {
            return (options & BuildOptions.Development) != 0 &&
                Array.Exists((defines ?? string.Empty).Split(';'), define => define.Trim() == RuntimeDefine);
        }

        internal static void DeleteStamp()
        {
            if (File.Exists(StampPath))
            {
                AssetDatabase.DeleteAsset(StampPath);
            }
        }
    }
}
