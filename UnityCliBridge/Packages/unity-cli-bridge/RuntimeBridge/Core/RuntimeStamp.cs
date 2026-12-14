using System;
using Newtonsoft.Json.Linq;
using UnityEngine;

namespace UnityCliBridge.RuntimeBridge
{
    /// <summary>
    /// Build stamp written into the Player at build time by the Editor-side
    /// RuntimeBuildStamp (IPreprocessBuildWithReport) as a Resources text
    /// asset (design §3). Carries the values a Player cannot know on its own:
    /// the bridge (package) version and the originating project path used in
    /// the discovery lockfile. Missing stamp (e.g. a build made without the
    /// Editor part of the package) degrades to nulls, never to a crash.
    /// </summary>
    internal static class RuntimeStamp
    {
        internal const string ResourcesPath = "UnityCliBridge/RuntimeStamp";

        private static bool resolved;
        private static string bridgeVersion;
        private static string projectPath;
        internal static string AuthToken { get { Resolve(); return authToken; } }
        internal static int ConfiguredPort { get { Resolve(); return configuredPort; } }
        private static string authToken;
        private static int configuredPort;

        internal static string BridgeVersion { get { Resolve(); return bridgeVersion; } }
        internal static string ProjectPath { get { Resolve(); return projectPath; } }

        private static void Resolve()
        {
            if (resolved) return;
            resolved = true;
            try
            {
                var asset = Resources.Load<TextAsset>(ResourcesPath);
                if (asset == null) return;
                var json = JObject.Parse(asset.text);
                bridgeVersion = json.Value<string>("bridgeVersion");
                projectPath = json.Value<string>("projectPath");
                authToken = json.Value<string>("authToken");
                configuredPort = json.Value<int?>("configuredPort") ?? 0;
            }
            catch (Exception ex)
            {
                Debug.LogWarning($"[unity-cli] Failed to read runtime build stamp: {ex.GetType().Name}");
            }
        }
    }
}
