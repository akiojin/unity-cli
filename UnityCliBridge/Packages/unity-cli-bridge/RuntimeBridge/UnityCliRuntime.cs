namespace UnityCliBridge.RuntimeBridge
{
    /// <summary>
    /// Code-level settings for the Player runtime bridge (Issue #577, design §4.3).
    /// There is deliberately no Project Settings UI in v1 (deferred to v1.1);
    /// set these from game code before the first scene loads if the defaults
    /// are not enough. Environment variables UNITY_CLI_HOST / UNITY_CLI_PORT /
    /// UNITY_CLI_PORT_OVERRIDE take precedence, mirroring the Editor bridge.
    /// </summary>
    public static class UnityCliRuntime
    {
        /// <summary>
        /// The bridge starts automatically only in Development Builds
        /// (<see cref="UnityEngine.Debug.isDebugBuild"/>). Set this to true to
        /// also start it in non-Development builds; a warning is logged and
        /// stamped into the build log whenever this path is taken.
        /// </summary>
        public static bool AllowInNonDevelopmentBuilds { get; set; }

        /// <summary>
        /// Bind host override. Null/empty means loopback (127.0.0.1), matching
        /// the Editor bridge default. Binding a non-loopback address logs the
        /// same plaintext-token warning as the Editor bridge.
        /// </summary>
        public static string BindHost { get; set; }

        /// <summary>Configured port. 0 means the default (6400, +20 fallback).</summary>
        public static int Port { get; set; }
    }
}
