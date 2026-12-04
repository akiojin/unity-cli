using System;

namespace UnityCliBridge.Tools
{
    /// <summary>
    /// Which endpoints a project-local tool may run on (Issue #577).
    /// The default is Editor-only, preserving the pre-runtime behaviour.
    /// This file lives in the shared Runtime assembly (`Runtime/Tools/`)
    /// together with <see cref="UnityCliArgAttribute"/> and
    /// CustomToolParameter; the namespace stays `UnityCliBridge.Tools`
    /// so user code does not change.
    /// </summary>
    [Flags]
    public enum ToolTargets
    {
        Editor = 1,
        Player = 2,
        Both = Editor | Player,
    }

    /// <summary>
    /// Exposes a public static method as a project-local unity-cli tool.
    /// Methods run synchronously on the Unity main thread. Editor-targeted
    /// tools belong in an Editor folder or an Editor-only assembly;
    /// Player-targeted tools belong in a runtime assembly and must be
    /// reachable under UNITY_CLI_RUNTIME (see design §4.2). No CLI rebuild
    /// is needed either way.
    /// </summary>
    [AttributeUsage(AttributeTargets.Method, AllowMultiple = false, Inherited = false)]
    public sealed class UnityCliToolAttribute : Attribute
    {
        public string Name { get; }
        public string Description { get; set; }
        /// <summary>Set false only for methods without side effects. Defaults to true for dry-run.</summary>
        public bool Mutating { get; set; } = true;
        /// <summary>Endpoints this tool targets. Defaults to Editor only.</summary>
        public ToolTargets Targets { get; set; } = ToolTargets.Editor;

        public UnityCliToolAttribute(string name) => Name = name;
    }
}
