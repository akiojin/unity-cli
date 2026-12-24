#pragma warning disable UAC0009 // Unity 6 still supplies the per-build symbol.
#if !UNITY_7000_0_OR_NEWER && DEVELOPMENT_BUILD
#define UNITY_CLI_DEVELOPMENT_PLAYER
#endif
#pragma warning restore UAC0009
#if UNITY_EDITOR || (UNITY_CLI_DEVELOPMENT_PLAYER && UNITY_CLI_RUNTIME)
using System;
using UnityEngine;

namespace UnityCliBridge
{
    // Optional RuntimeBridge hooks. Negative IDs leave positive IDs available to the game.
    internal static class InputObservation
    {
        private static long next;
        internal static Action<long, string, string, int?> Inject;
        internal static Action<long> Apply;
        internal static Action<long, int> Consume;
        internal static long? Current { get; private set; }
        internal static long NewId() => --next;

        internal static void Begin(long id, string sequence, string reason, int? requested)
        {
            Current = id;
            Inject?.Invoke(id, sequence, reason, requested);
        }

        internal static void End(long id, bool applied)
        {
            Current = null;
            if (applied) Apply?.Invoke(id);
        }
    }
}
#endif
