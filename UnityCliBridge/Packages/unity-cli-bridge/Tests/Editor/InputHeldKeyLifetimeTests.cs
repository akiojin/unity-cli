#if UNITY_EDITOR && ENABLE_INPUT_SYSTEM && UNITY_INPUT_SYSTEM_PACKAGE
using System.Collections;
using System.Linq;
using Newtonsoft.Json.Linq;
using NUnit.Framework;
using UnityCliBridge.Handlers;
using UnityEditor;
using UnityEngine.InputSystem;
using UnityEngine.InputSystem.LowLevel;
using UnityEngine.TestTools;

namespace UnityCliBridge.Tests
{
    /// <summary>
    /// Regression tests for issue #596: a key the bridge holds down when Play Mode ends
    /// must not stay held in Edit Mode or in the next Play session.
    /// </summary>
    public class InputHeldKeyLifetimeTests
    {
        private static readonly string[] TestKeys = { "space", "a", "leftShift" };

        [UnitySetUp]
        public IEnumerator StartInEditModeWithoutHeldKeys()
        {
            if (EditorApplication.isPlaying)
                yield return new ExitPlayMode();
            ReleaseTestKeys();
        }

        [UnityTearDown]
        public IEnumerator ExitPlayModeAfterTest()
        {
            if (EditorApplication.isPlaying)
                yield return new ExitPlayMode();
            ReleaseTestKeys();
        }

        [UnityTest]
        public IEnumerator HeldKeys_AreReleasedWhenPlayModeEnds()
        {
            yield return new EnterPlayMode();
            Keyboard("press", "space");
            AssertSuccess(InputSystemHandler.SimulateKeyboardInput(new JObject
            {
                ["action"] = "combo", ["keys"] = new JArray("leftShift", "a"), ["holdSeconds"] = 60
            }));
            Assert.AreEqual(TestKeys.Length, HeldTestKeys().Length,
                "keys held during the Play session: " + string.Join(", ", HeldTestKeys()));

            yield return new ExitPlayMode();
            CollectionAssert.IsEmpty(HeldTestKeys(), "held keys must be released when Play Mode ends");
            // The unfinished hold would otherwise release the same keys in the next session.
            var state = JObject.FromObject(InputSystemHandler.GetCurrentInputState(new JObject()));
            Assert.AreEqual(0, state["scheduledReleaseCount"]?.ToObject<int>(), "holds of the ended session");

            yield return new EnterPlayMode();
            CollectionAssert.IsEmpty(HeldTestKeys(), "no key is held when the next Play session starts");
        }

        [UnityTest]
        public IEnumerator Key_CanBePressedAgainInTheNextPlaySession()
        {
            yield return new EnterPlayMode();
            Keyboard("press", "space");
            yield return new ExitPlayMode();

            yield return new EnterPlayMode();
            // Subscribed after the last Play Mode change: a domain reload drops handlers.
            InputSystem.onAfterUpdate += RecordSpaceInPlayerUpdate;
            try
            {
                yield return WaitForSpaceInGame(false, "space must not be held before any input");

                // With the key still recorded as held, this press changed nothing.
                Keyboard("press", "space");
                yield return WaitForSpaceInGame(true, "press in the next Play session must reach the game");

                Keyboard("release", "space");
                yield return WaitForSpaceInGame(false, "release in the next Play session must reach the game");
            }
            finally
            {
                InputSystem.onAfterUpdate -= RecordSpaceInPlayerUpdate;
            }
        }

        private static bool? spaceInGame;

        // The game reads the player's state buffers, this test runs in the Editor loop:
        // sample the key where a game script would see it.
        private static void RecordSpaceInPlayerUpdate()
        {
            if (!EditorApplication.isPlaying || InputState.currentUpdateType != InputUpdateType.Dynamic)
                return;
            var keyboard = InputSystem.devices.OfType<Keyboard>().FirstOrDefault(device => device.added);
            if (keyboard != null)
                spaceInGame = keyboard.spaceKey.isPressed;
        }

        private static IEnumerator WaitForSpaceInGame(bool expected, string message)
        {
            spaceInGame = null;
            for (int frame = 0; frame < 120 && spaceInGame != expected; frame++)
                yield return null;
            Assert.AreEqual(expected, spaceInGame, message);
        }

        private static void ReleaseTestKeys()
        {
            foreach (var key in TestKeys)
                Keyboard("release", key);
        }

        private static void Keyboard(string action, string key)
        {
            AssertSuccess(InputSystemHandler.SimulateKeyboardInput(new JObject
            {
                ["action"] = action, ["key"] = key
            }));
        }

        // Only the keys this test presses: a person typing on the host must not fail it.
        private static string[] HeldTestKeys()
        {
            var state = JObject.FromObject(InputSystemHandler.GetCurrentInputState(new JObject()));
            Assert.IsNull(state["error"], state.ToString());
            var keys = state["keyboard"]?["pressedKeys"] as JArray;
            if (keys == null)
                return new string[0];
            return keys.Select(key => key.ToString())
                .Where(key => TestKeys.Contains(key, System.StringComparer.OrdinalIgnoreCase))
                .ToArray();
        }

        private static void AssertSuccess(object result)
        {
            var json = JObject.FromObject(result);
            Assert.IsNull(json["error"], json.ToString());
        }
    }
}
#endif
