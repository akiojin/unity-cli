#if UNITY_EDITOR && ENABLE_INPUT_SYSTEM && UNITY_INPUT_SYSTEM_PACKAGE
using System.Collections;
using System.Linq;
using System.Reflection;
using Newtonsoft.Json.Linq;
using NUnit.Framework;
using UnityCliBridge.Handlers;
using UnityEditor;
using UnityEngine.InputSystem;
using UnityEngine.TestTools;

namespace UnityCliBridge.Tests
{
    /// <summary>
    /// Regression tests for issue #584: the virtual mouse / gamepad / touchscreen the bridge
    /// adds for input simulation in Play Mode must not pile up across Play sessions.
    /// </summary>
    public class InputVirtualDeviceLifetimeTests
    {
        private const string VirtualDevicePrefix = "UnityCliVirtual";

        [UnitySetUp]
        public IEnumerator RemoveLeftoverVirtualDevices()
        {
            if (EditorApplication.isPlaying)
                yield return new ExitPlayMode();
            // Devices left behind by an Editor session that predates the fix.
            foreach (var device in VirtualPointerAndGamepadDevices())
                InputSystem.RemoveDevice(device);
        }

        [UnityTearDown]
        public IEnumerator ExitPlayModeAfterTest()
        {
            if (EditorApplication.isPlaying)
                yield return new ExitPlayMode();
        }

        [UnityTest]
        public IEnumerator VirtualDevices_DoNotAccumulateAcrossPlaySessions()
        {
            yield return new EnterPlayMode();
            SimulatePointerAndGamepadInput();
            AssertOneVirtualDevicePerKind("first Play session");

            yield return new ExitPlayMode();
            CollectionAssert.IsEmpty(VirtualDeviceNames(), "virtual devices must be removed when Play Mode ends");

            yield return new EnterPlayMode();
            SimulatePointerAndGamepadInput();
            AssertOneVirtualDevicePerKind("second Play session");

            yield return new ExitPlayMode();
            CollectionAssert.IsEmpty(VirtualDeviceNames(), "virtual devices must be removed when Play Mode ends");
        }

        [UnityTest]
        public IEnumerator VirtualDevices_AreReusedWhenTheHandlerCacheIsLost()
        {
            yield return new EnterPlayMode();
            SimulatePointerAndGamepadInput();
            AssertOneVirtualDevicePerKind("before the cache is lost");

            // A domain reload during Play Mode (script recompile) resets the handler's
            // static device cache while the devices themselves stay in the Input System.
            var cache = typeof(InputSystemHandler).GetField("activeDevices", BindingFlags.NonPublic | BindingFlags.Static);
            Assert.IsNotNull(cache, "InputSystemHandler.activeDevices not found");
            ((IDictionary)cache.GetValue(null)).Clear();

            SimulatePointerAndGamepadInput();
            AssertOneVirtualDevicePerKind("after the cache is lost");
        }

        private static void SimulatePointerAndGamepadInput()
        {
            AssertSuccess(InputSystemHandler.SimulateMouseInput(new JObject
            {
                ["action"] = "move", ["x"] = 10, ["y"] = 10, ["absolute"] = true
            }));
            AssertSuccess(InputSystemHandler.SimulateGamepadInput(new JObject
            {
                ["action"] = "stick", ["stick"] = "left", ["x"] = 0f, ["y"] = 0f
            }));
            AssertSuccess(InputSystemHandler.SimulateTouchInput(new JObject
            {
                ["action"] = "tap", ["x"] = 10, ["y"] = 10
            }));
        }

        private static InputDevice[] VirtualPointerAndGamepadDevices()
        {
            return InputSystem.devices
                .Where(device => (device is Mouse || device is Gamepad || device is Touchscreen) &&
                                 device.name.StartsWith(VirtualDevicePrefix, System.StringComparison.Ordinal))
                .ToArray();
        }

        private static string[] VirtualDeviceNames()
        {
            return VirtualPointerAndGamepadDevices().Select(device => device.name).ToArray();
        }

        private static void AssertOneVirtualDevicePerKind(string when)
        {
            var names = string.Join(", ", VirtualDeviceNames());
            var devices = VirtualPointerAndGamepadDevices();
            Assert.AreEqual(1, devices.Count(device => device is Mouse), $"virtual mice {when}: {names}");
            Assert.AreEqual(1, devices.Count(device => device is Gamepad), $"virtual gamepads {when}: {names}");
            Assert.AreEqual(1, devices.Count(device => device is Touchscreen), $"virtual touchscreens {when}: {names}");
        }

        private static void AssertSuccess(object result)
        {
            var json = JObject.FromObject(result);
            Assert.IsNull(json["error"], json.ToString());
        }
    }
}
#endif
