#if UNITY_EDITOR && ENABLE_INPUT_SYSTEM
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using Newtonsoft.Json.Linq;
using NUnit.Framework;
using UnityEditor;
using UnityEngine;
using UnityEngine.InputSystem;
using UnityEngine.TestTools;

namespace UnityCliBridge.Tests.PlayMode
{
    /// <summary>
    /// Regression tests for issue #570: input simulated from the Editor loop (where CLI
    /// commands run) must be visible to game code that polls
    /// wasPressedThisFrame / wasReleasedThisFrame in MonoBehaviour.Update().
    /// </summary>
    public class InputPollingEdgePlayModeTests
    {
        private const int SettleFrames = 5;

        private InputPollingEdgeProbe _probe;
        private HashSet<int> _existingDeviceIds;
        private InputSettings.UpdateMode _previousUpdateMode;

        [SetUp]
        public void SetUp()
        {
            _existingDeviceIds = new HashSet<int>(InputSystem.devices.Select(device => device.deviceId));
            _previousUpdateMode = InputSystem.settings.updateMode;
            InputSystem.settings.updateMode = InputSettings.UpdateMode.ProcessEventsInDynamicUpdate;
            _probe = new GameObject("UnityCli_InputPollingEdgeProbe").AddComponent<InputPollingEdgeProbe>();
        }

        [TearDown]
        public void TearDown()
        {
            if (_probe != null)
                Object.Destroy(_probe.gameObject);
            InputSystem.settings.updateMode = _previousUpdateMode;
            foreach (var device in InputSystem.devices.ToArray())
            {
                if (!_existingDeviceIds.Contains(device.deviceId) &&
                    device.name.StartsWith("UnityCliVirtual", System.StringComparison.Ordinal))
                    InputSystem.RemoveDevice(device);
            }
        }

        [UnityTest]
        public IEnumerator KeyboardPressAndRelease_FromEditorUpdate_AreEachPolledOnce()
        {
            yield return Settle();

            var actionValues = new List<float>();
            using (var action = new InputAction("space", InputActionType.PassThrough, "<Keyboard>/space"))
            {
                action.performed += context => actionValues.Add(context.ReadValue<float>());
                action.Enable();

                yield return FromEditorUpdate("SimulateKeyboardInput", new JObject { ["action"] = "press", ["key"] = "space" });
                yield return Settle();
                Assert.AreEqual(1, _probe.KeyboardPresses, "wasPressedThisFrame must be true in exactly one Update() after a press");
                Assert.AreEqual(0, _probe.KeyboardReleases);
                Assert.IsTrue(_probe.KeyboardHeld, "the key must stay held until released");

                yield return FromEditorUpdate("SimulateKeyboardInput", new JObject { ["action"] = "release", ["key"] = "space" });
                yield return Settle();
                Assert.AreEqual(1, _probe.KeyboardPresses);
                Assert.AreEqual(1, _probe.KeyboardReleases, "wasReleasedThisFrame must be true in exactly one Update() after a release");
                Assert.IsFalse(_probe.KeyboardHeld);

                // Actions (#244) are notified by the same update, once per change.
                CollectionAssert.AreEqual(new[] { 1f, 0f }, actionValues);
            }
        }

        [UnityTest]
        public IEnumerator KeyboardHoldSeconds_FromEditorUpdate_PollsPressAndScheduledRelease()
        {
            yield return Settle();

            yield return FromEditorUpdate("SimulateKeyboardInput", new JObject
            {
                ["action"] = "press", ["key"] = "space", ["holdSeconds"] = 0.05
            });
            var deadline = Time.realtimeSinceStartup + 5f;
            while (_probe.KeyboardReleases == 0 && Time.realtimeSinceStartup < deadline)
                yield return null;
            yield return Settle();

            Assert.AreEqual(1, _probe.KeyboardPresses);
            Assert.AreEqual(1, _probe.KeyboardReleases, "the scheduled release must be polled once");
            Assert.GreaterOrEqual(_probe.KeyboardHeldFrames, 1, "the key must be seen held between press and release");
        }

        [UnityTest]
        public IEnumerator MouseButtonAndClick_FromEditorUpdate_AreEachPolledOnce()
        {
            // Create the virtual mouse first so the game is already polling its buttons.
            yield return FromEditorUpdate("SimulateMouseInput", new JObject
            {
                ["action"] = "move", ["x"] = 10, ["y"] = 10, ["absolute"] = true
            });
            yield return Settle();

            yield return FromEditorUpdate("SimulateMouseInput", new JObject
            {
                ["action"] = "button", ["button"] = "left", ["buttonAction"] = "press"
            });
            yield return Settle();
            Assert.AreEqual(1, _probe.MousePresses, "wasPressedThisFrame must be true in exactly one Update() after a press");
            Assert.AreEqual(0, _probe.MouseReleases);
            Assert.IsTrue(_probe.MouseHeld);

            yield return FromEditorUpdate("SimulateMouseInput", new JObject
            {
                ["action"] = "button", ["button"] = "left", ["buttonAction"] = "release"
            });
            yield return Settle();
            Assert.AreEqual(1, _probe.MousePresses);
            Assert.AreEqual(1, _probe.MouseReleases, "wasReleasedThisFrame must be true in exactly one Update() after a release");

            yield return FromEditorUpdate("SimulateMouseInput", new JObject
            {
                ["action"] = "click", ["button"] = "left", ["clickCount"] = 1
            });
            yield return Settle();
            Assert.AreEqual(2, _probe.MousePresses, "a click must be polled as one press");
            Assert.AreEqual(2, _probe.MouseReleases, "a click must be polled as one release");
            Assert.IsFalse(_probe.MouseHeld);
        }

        [UnityTest]
        public IEnumerator GamepadButton_FromEditorUpdate_IsPolledOnce()
        {
            // Create the virtual gamepad first so the game is already polling its buttons.
            yield return FromEditorUpdate("SimulateGamepadInput", new JObject
            {
                ["action"] = "stick", ["stick"] = "left", ["x"] = 0f, ["y"] = 0f
            });
            yield return Settle();

            yield return FromEditorUpdate("SimulateGamepadInput", new JObject
            {
                ["action"] = "button", ["button"] = "a", ["buttonAction"] = "press"
            });
            yield return Settle();
            Assert.AreEqual(1, _probe.GamepadPresses, "wasPressedThisFrame must be true in exactly one Update() after a press");
            Assert.AreEqual(0, _probe.GamepadReleases);
            Assert.IsTrue(_probe.GamepadHeld);

            yield return FromEditorUpdate("SimulateGamepadInput", new JObject
            {
                ["action"] = "button", ["button"] = "a", ["buttonAction"] = "release"
            });
            yield return Settle();
            Assert.AreEqual(1, _probe.GamepadPresses);
            Assert.AreEqual(1, _probe.GamepadReleases, "wasReleasedThisFrame must be true in exactly one Update() after a release");
            Assert.IsFalse(_probe.GamepadHeld);
        }

        private static IEnumerator Settle()
        {
            for (int i = 0; i < SettleFrames; i++)
                yield return null;
        }

        /// <summary>
        /// Runs the handler from EditorApplication.update, which is where the bridge
        /// executes CLI commands, rather than from inside the player loop.
        /// </summary>
        private static IEnumerator FromEditorUpdate(string methodName, JObject parameters)
        {
            bool done = false;
            System.Exception failure = null;
            JObject result = null;

            void Tick()
            {
                EditorApplication.update -= Tick;
                // The bridge marks its command queue as being processed while it runs handlers.
                bool wasProcessing = (bool)BridgeProcessingFlag.GetValue(null);
                BridgeProcessingFlag.SetValue(null, true);
                try
                {
                    result = InvokeInputHandler(methodName, parameters);
                }
                catch (System.Exception e)
                {
                    failure = e;
                }
                finally
                {
                    BridgeProcessingFlag.SetValue(null, wasProcessing);
                }

                done = true;
            }

            EditorApplication.update += Tick;
            while (!done)
                yield return null;

            Assert.IsNull(failure, failure?.ToString());
            Assert.NotNull(result);
            Assert.IsNull(result["error"], result["error"]?.ToString());
        }

        private static System.Reflection.FieldInfo BridgeProcessingFlag
        {
            get
            {
                var processingFlag = FindBridgeType("UnityCliBridge.Core.UnityCliBridge").GetField("isProcessingCommand",
                    System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Static);
                Assert.IsNotNull(processingFlag, "UnityCliBridge.isProcessingCommand not found");
                return processingFlag;
            }
        }

        private static System.Type FindBridgeType(string fullName)
        {
            foreach (var assembly in System.AppDomain.CurrentDomain.GetAssemblies())
            {
                var type = assembly.GetType(fullName);
                if (type != null)
                    return type;
            }

            Assert.Fail($"{fullName} not found (Editor assembly not loaded).");
            return null;
        }

        private static JObject InvokeInputHandler(string methodName, JObject parameters)
        {
            var handlerType = FindBridgeType("UnityCliBridge.Handlers.InputSystemHandler");
            var method = handlerType.GetMethod(methodName, System.Reflection.BindingFlags.Public | System.Reflection.BindingFlags.Static);
            Assert.IsNotNull(method, $"InputSystemHandler.{methodName} not found");
            var result = method.Invoke(null, new object[] { parameters });
            return result as JObject ?? JObject.FromObject(result);
        }
    }

    /// <summary>
    /// Reads input the way ordinary game code does: by polling button edges in Update().
    /// </summary>
    public sealed class InputPollingEdgeProbe : MonoBehaviour
    {
        public int KeyboardPresses { get; private set; }
        public int KeyboardReleases { get; private set; }
        public bool KeyboardHeld { get; private set; }
        public int KeyboardHeldFrames { get; private set; }
        public int MousePresses { get; private set; }
        public int MouseReleases { get; private set; }
        public bool MouseHeld { get; private set; }
        public int GamepadPresses { get; private set; }
        public int GamepadReleases { get; private set; }
        public bool GamepadHeld { get; private set; }

        private void Update()
        {
            bool keyboardHeld = false, mouseHeld = false, gamepadHeld = false;
            foreach (var device in InputSystem.devices)
            {
                if (device is Keyboard keyboard)
                {
                    if (keyboard.spaceKey.wasPressedThisFrame) KeyboardPresses++;
                    if (keyboard.spaceKey.wasReleasedThisFrame) KeyboardReleases++;
                    keyboardHeld |= keyboard.spaceKey.isPressed;
                }
                else if (device is Mouse mouse)
                {
                    if (mouse.leftButton.wasPressedThisFrame) MousePresses++;
                    if (mouse.leftButton.wasReleasedThisFrame) MouseReleases++;
                    mouseHeld |= mouse.leftButton.isPressed;
                }
                else if (device is Gamepad gamepad)
                {
                    if (gamepad.buttonSouth.wasPressedThisFrame) GamepadPresses++;
                    if (gamepad.buttonSouth.wasReleasedThisFrame) GamepadReleases++;
                    gamepadHeld |= gamepad.buttonSouth.isPressed;
                }
            }

            KeyboardHeld = keyboardHeld;
            MouseHeld = mouseHeld;
            GamepadHeld = gamepadHeld;
            if (keyboardHeld) KeyboardHeldFrames++;
        }
    }
}
#endif
