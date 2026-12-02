using System;

namespace UnityCliBridge.Tools
{
    /// <summary>
    /// Which endpoints a project-local tool may run on (Issue #577).
    /// The default is Editor-only, preserving the pre-runtime behaviour.
    /// NOTE: this file is scheduled to move to the shared Runtime assembly
    /// (`Runtime/Tools/`) together with <see cref="UnityCliArgAttribute"/>
    /// and CustomToolParameter; the namespace stays `UnityCliBridge.Tools`
    /// so user code does not change. The move itself is deferred until it
    /// can be compile-verified in a Unity Editor (see plan Phase 2).
    /// </summary>
    [Flags]
    public enum ToolTargets
    {
        Editor = 1,
        Player = 2,
        Both = Editor | Player,
    }

    /// <summary>
    /// Exposes a public static Editor method as a project-local unity-cli tool.
    /// Methods run synchronously on the Unity main thread. Put them in an Editor
    /// folder or an Editor-only assembly; no CLI rebuild is needed.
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
