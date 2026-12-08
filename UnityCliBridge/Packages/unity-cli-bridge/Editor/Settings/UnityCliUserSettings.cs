using System;
using UnityEditor;

namespace UnityCliBridge.Settings
{
    /// <summary>
    /// unity-cli settings that belong to this computer, not to a Unity project.
    /// They are kept in EditorPrefs, so they apply to every project of the current
    /// user and never reach version control. unity-cli reads the same store when it
    /// starts, also while no Editor is running.
    /// </summary>
    internal static class UnityCliUserSettings
    {
        /// <summary>EditorPrefs key. unity-cli reads this name: keep both in step.</summary>
        internal const string AutoUpdateKey = "UnityCli.Cli.AutoUpdate";

        /// <summary>Set to 1, this environment variable turns auto-update off whatever the setting says.</summary>
        internal const string AutoUpdateOptOutEnv = "UNITY_CLI_NO_AUTO_UPDATE";

        /// <summary>Whether unity-cli may replace itself with a newer release in the background.</summary>
        internal static bool AutoUpdate
        {
            get => EditorPrefs.GetBool(AutoUpdateKey, true);
            set => EditorPrefs.SetBool(AutoUpdateKey, value);
        }

        /// <summary>
        /// True when the opt-out variable is set in the Editor's own environment. A
        /// shell that runs unity-cli can have a different environment.
        /// </summary>
        internal static bool AutoUpdateDisabledByEnvironment =>
            Environment.GetEnvironmentVariable(AutoUpdateOptOutEnv) == "1";
    }
}
