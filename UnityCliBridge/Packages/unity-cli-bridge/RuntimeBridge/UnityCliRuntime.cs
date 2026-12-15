namespace UnityCliBridge.RuntimeBridge
{
    /// <summary>
    /// Code-level settings for the Player runtime bridge (Issue #577, design §4.3).
    /// There is deliberately no Project Settings UI in v1 (deferred to v1.1);
    /// set these from game code before the first scene loads if the defaults
    /// are not enough. Environment variables UNITY_CLI_HOST / UNITY_CLI_PORT /
    /// UNITY_CLI_PORT_OVERRIDE take precedence, mirroring the Editor bridge.
    /// This type exists only in the Editor and in Development Builds; wrap
    /// guard references with UNITY_CLI_RUNTIME and one of UNITY_EDITOR,
    /// DEVELOPMENT_BUILD (Unity 6) or UNITY_CLI_DEVELOPMENT_PLAYER (Unity 7).
    /// </summary>
    public static class UnityCliRuntime
    {
        /// <summary>Set before scene load to measure a bundled build without starting the host.</summary>
        public static bool DisableStartup { get; set; }

        /// <summary>
        /// No effect. This assembly is compiled only into Development Builds
        /// when explicitly enabled, so the
        /// bridge cannot be enabled in a non-Development build (Issue #581).
        /// </summary>
        [System.Obsolete("Has no effect: the runtime bridge is not compiled into non-Development builds.")]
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
