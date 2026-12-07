using NUnit.Framework;
using UnityCliBridge.Settings;
using UnityEditor;

namespace UnityCliBridge.Tests
{
    public class UnityCliUserSettingsTests
    {
        private bool hadValue;
        private bool previous;

        [SetUp]
        public void SetUp()
        {
            hadValue = EditorPrefs.HasKey(UnityCliUserSettings.AutoUpdateKey);
            previous = EditorPrefs.GetBool(UnityCliUserSettings.AutoUpdateKey, true);
            EditorPrefs.DeleteKey(UnityCliUserSettings.AutoUpdateKey);
        }

        [TearDown]
        public void TearDown()
        {
            if (hadValue) EditorPrefs.SetBool(UnityCliUserSettings.AutoUpdateKey, previous);
            else EditorPrefs.DeleteKey(UnityCliUserSettings.AutoUpdateKey);
        }

        [Test]
        public void KeyIsTheOneUnityCliReads()
        {
            // src/core/editor_prefs.rs reads this exact name.
            Assert.AreEqual("UnityCli.Cli.AutoUpdate", UnityCliUserSettings.AutoUpdateKey);
            Assert.AreEqual("UNITY_CLI_NO_AUTO_UPDATE", UnityCliUserSettings.AutoUpdateOptOutEnv);
        }

        [Test]
        public void AutoUpdateIsOnUntilItIsTurnedOff()
        {
            Assert.IsTrue(UnityCliUserSettings.AutoUpdate);
            Assert.IsFalse(EditorPrefs.HasKey(UnityCliUserSettings.AutoUpdateKey), "reading must not write");
        }

        [Test]
        public void AutoUpdateIsStoredInEditorPrefs()
        {
            UnityCliUserSettings.AutoUpdate = false;
            Assert.IsFalse(UnityCliUserSettings.AutoUpdate);
            Assert.IsTrue(EditorPrefs.HasKey(UnityCliUserSettings.AutoUpdateKey));
            Assert.IsFalse(EditorPrefs.GetBool(UnityCliUserSettings.AutoUpdateKey, true));

            UnityCliUserSettings.AutoUpdate = true;
            Assert.IsTrue(EditorPrefs.GetBool(UnityCliUserSettings.AutoUpdateKey, false));
        }
    }
}
