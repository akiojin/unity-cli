using System;
using UnityEditor;

namespace UnityCliBridge.Helpers
{
    /// <summary>
    /// Defers work to the next Editor tick without depending on focus.
    /// EditorApplication.update keeps ticking while the Editor is in the
    /// background; EditorApplication.delayCall is not pumped there, so work
    /// deferred with it can wait until the Editor window is focused again
    /// (Issue #578).
    /// </summary>
    public static class EditorUpdateScheduler
    {
        /// <summary>
        /// Runs <paramref name="action"/> once on the next EditorApplication.update.
        /// The callback is removed before the action runs, so an exception
        /// cannot make it run again.
        /// </summary>
        public static void OnNextUpdate(Action action)
        {
            if (action == null) throw new ArgumentNullException(nameof(action));
            EditorApplication.CallbackFunction once = null;
            once = () =>
            {
                EditorApplication.update -= once;
                action();
            };
            EditorApplication.update += once;
        }
    }
}
