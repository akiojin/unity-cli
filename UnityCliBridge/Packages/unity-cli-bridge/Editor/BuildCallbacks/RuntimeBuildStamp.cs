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
            if (!Array.Exists(defines.Split(';'), define => define.Trim() == RuntimeDefine))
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

        private static void DeleteStamp()
        {
            if (File.Exists(StampPath))
            {
                AssetDatabase.DeleteAsset(StampPath);
            }
        }
    }
}
