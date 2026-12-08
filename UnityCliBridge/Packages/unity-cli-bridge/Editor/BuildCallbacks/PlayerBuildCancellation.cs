using UnityEditor;
using UnityEditor.Build;
using UnityEditor.Build.Reporting;
using UnityCliBridge.Handlers;

namespace UnityCliBridge
{
    /// <summary>
    /// Stops a running build_player build after cancel_build. Unity offers no
    /// API to abort BuildPipeline.BuildPlayer from outside, but a
    /// BuildFailedException thrown from a build callback fails the build.
    /// These callbacks are the checkpoints: before the build starts, after
    /// the Player scripts are compiled, and before each scene is processed.
    /// Builds that were not started by build_player are never affected.
    /// </summary>
    internal sealed class PlayerBuildCancellation :
        IPreprocessBuildWithReport, IPostBuildPlayerScriptDLLs, IProcessSceneWithReport
    {
        internal const string Message = "Player build cancelled by cancel_build.";

        public int callbackOrder => int.MinValue;

        public void OnPreprocessBuild(BuildReport report) => ThrowIfCancelled();

        public void OnPostBuildPlayerScriptDLLs(BuildReport report) => ThrowIfCancelled();

        // Also invoked without a report when entering Play Mode; only builds count.
        public void OnProcessScene(UnityEngine.SceneManagement.Scene scene, BuildReport report)
        {
            if (report != null) ThrowIfCancelled();
        }

        internal static void ThrowIfCancelled()
        {
            if (PlayerBuildHandler.IsCancelRequested) throw new BuildFailedException(Message);
        }
    }
}
