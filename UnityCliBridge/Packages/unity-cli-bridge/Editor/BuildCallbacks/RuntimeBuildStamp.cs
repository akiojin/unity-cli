using System;
using System.IO;
using Newtonsoft.Json.Linq;
using UnityEditor;
using UnityEditor.Build;
using UnityEditor.Build.Reporting;
using UnityEditor.PackageManager;
using UnityEngine;

namespace UnityCliBridge
{
    internal sealed class RuntimeBuildStamp : IPreprocessBuildWithReport, IPostprocessBuildWithReport
    {
        private const string StampPath = "Assets/Resources/UnityCliBridge/RuntimeStamp.json";
        private const string RuntimeDefine = "UNITY_CLI_RUNTIME";

        public int callbackOrder => 0;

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
                ["bridgeVersion"] = package?.version,
                ["projectPath"] = Path.GetDirectoryName(Application.dataPath)
            };

            Directory.CreateDirectory(Path.GetDirectoryName(StampPath));
            File.WriteAllText(StampPath, stamp.ToString());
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

        private static void DeleteStamp()
        {
            if (File.Exists(StampPath))
            {
                AssetDatabase.DeleteAsset(StampPath);
            }
        }
    }
}
