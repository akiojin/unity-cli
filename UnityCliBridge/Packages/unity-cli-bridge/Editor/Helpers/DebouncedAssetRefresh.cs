using UnityEditor;

namespace UnityCliBridge.Helpers
{
    /// <summary>
    /// Coalesces multiple refresh requests into a single AssetDatabase.Refresh call.
    /// Reduces editor stalls from frequent refreshes across handlers.
    /// </summary>
    public static class DebouncedAssetRefresh
    {
        private static bool _scheduled;

        /// <summary>
        /// Request a debounced AssetDatabase.Refresh. Multiple calls within the same Editor tick
        /// (or before the scheduled callback runs) will be coalesced into a single refresh.
        /// </summary>
        public static void Request()
        {
            if (_scheduled) return;
            _scheduled = true;
            // Not delayCall: a background Editor does not pump it, so the refresh
            // (and every later request, coalesced into it) would wait for focus.
            EditorUpdateScheduler.OnNextUpdate(Run);
        }

        private static void Run()
        {
            _scheduled = false;
            if (EditorApplication.isPlaying || EditorApplication.isPlayingOrWillChangePlaymode)
            {
                return;
            }
            AssetDatabase.Refresh();
        }
    }
}
