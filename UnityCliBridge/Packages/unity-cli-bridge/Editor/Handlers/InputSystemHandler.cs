#if UNITY_EDITOR && ENABLE_INPUT_SYSTEM
using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using UnityEngine;
using UnityEditor;
using Newtonsoft.Json.Linq;
using UnityCliBridge.Logging;

// Conditionally include Input System namespaces only if available
// This prevents compilation errors when the package is not installed
#pragma warning disable CS0234 // Type or namespace does not exist
using UnityEngine.InputSystem;
using UnityEngine.InputSystem.LowLevel;
using UnityEngine.InputSystem.Controls;
#pragma warning restore CS0234

namespace UnityCliBridge.Handlers
{
    /// <summary>
    /// Handles Input System simulation operations for LLM control
    /// </summary>
    public static class InputSystemHandler
    {
        private const string VirtualMouseName = "UnityCliVirtualMouse";
        private const string VirtualKeyboardName = "UnityCliVirtualKeyboard";
        private const string VirtualGamepadName = "UnityCliVirtualGamepad";
        private const string VirtualTouchscreenName = "UnityCliVirtualTouchscreen";

        private static Dictionary<string, InputDevice> activeDevices = new Dictionary<string, InputDevice>();
        private static List<InputEventPtr> queuedEvents = new List<InputEventPtr>();
        private static bool isSimulationActive = false;

        private class ScheduledRelease
        {
            public double ReleaseTime;
            public int MinimumFrame;
            public Action Callback;
        }

        private static readonly List<ScheduledRelease> scheduledReleases = new List<ScheduledRelease>();

        private sealed class PendingStateChange
        {
            public InputDevice Device;
            public Action<InputUpdateType> Apply;
        }

        // Keyboard, mouse and gamepad changes waiting for the player's next input update
        // (see ApplyStateChange).
        private static readonly List<PendingStateChange> pendingStateChanges = new List<PendingStateChange>();
        // The state last requested for each device in play mode. A waiting change is not in
        // the device yet, and the Editor loop reads different state buffers than the game.
        private static readonly Dictionary<InputDevice, object> requestedDeviceStates = new Dictionary<InputDevice, object>();
        private static bool isForcingPlayerUpdate;
        private static bool isHandlingEditorUpdate;
        private sealed class TouchGesture
        {
            public Touchscreen Device;
            public int Id;
            public Vector2 Start;
            public Vector2 End;
            public double Duration;
            public double StartedAt;
            public bool Swipe;
            public bool Started;
            public bool AtEndpoint;
            public bool Released;
        }

        private static readonly List<TouchGesture> touchGestures = new List<TouchGesture>();
        private static int lastTouchUpdateFrame = -1;
        private static readonly System.Reflection.MethodInfo InputSystemUpdateWithType = typeof(InputSystem).GetMethod(
            "Update",
            System.Reflection.BindingFlags.Static | System.Reflection.BindingFlags.NonPublic,
            null,
            new[] { typeof(InputUpdateType) },
            null);

        // Virtual keyboard management
        private static Keyboard virtualKeyboard;
        private static HashSet<Key> pressedKeys = new HashSet<Key>();
        private static string simulatedTypedText = string.Empty;
        private static Vector2 simulatedMousePosition;
        private static bool simulatedMouseLeftButton;
        private static bool simulatedMouseRightButton;
        private static bool simulatedMouseMiddleButton;
        private static Vector2 simulatedMouseScroll;
        private static bool simulatedGamepadButtonA;
        private static bool simulatedGamepadButtonB;
        private static bool simulatedGamepadButtonX;
        private static bool simulatedGamepadButtonY;
        private static bool simulatedGamepadStart;
        private static bool simulatedGamepadSelect;
        private static bool simulatedGamepadLeftShoulder;
        private static bool simulatedGamepadRightShoulder;
        private static bool simulatedGamepadLeftStickButton;
        private static bool simulatedGamepadRightStickButton;
        private static Vector2 simulatedGamepadLeftStick;
        private static Vector2 simulatedGamepadRightStick;
        private static float simulatedGamepadLeftTrigger;
        private static float simulatedGamepadRightTrigger;
        private static Vector2 simulatedGamepadDpad;
        private static readonly List<object> simulatedActiveTouches = new List<object>();
        private static int simulatedTouchPressCount;
        private static int simulatedTouchReleaseCount;
        private static int simulatedTouchMaxSimultaneous;
        private static string simulatedTouchLast = "none";

        static InputSystemHandler()
        {
            InputSystem.onDeviceChange += OnDeviceChange;
            EditorApplication.update -= ProcessScheduledReleasesOnEditorUpdate;
            EditorApplication.update += ProcessScheduledReleasesOnEditorUpdate;
            InputSystem.onBeforeUpdate += ProcessTouchGestures;
            InputSystem.onBeforeUpdate += DeliverPendingStateChanges;
            EditorApplication.playModeStateChanged += OnTouchPlayModeChanged;
            EditorApplication.playModeStateChanged += OnPendingStateChangesPlayModeChanged;
            EditorApplication.playModeStateChanged += OnVirtualDevicesPlayModeChanged;
        }

        /// <summary>
        /// Simulates keyboard input
        /// </summary>
        public static object SimulateKeyboardInput(JObject parameters)
        {
            try
            {
                return HandleBatchedActions(parameters, HandleKeyboardAction, "keyboard");
            }
            catch (Exception e)
            {
                BridgeLogger.LogError("InputSystemHandler", $"Error in SimulateKeyboardInput: {e.Message}");
                return new { error = $"Failed to simulate keyboard input: {e.Message}" };
            }
        }

        private static object HandleKeyboardAction(JObject parameters)
        {
            EnsureStateChangeContext();
            ProcessScheduledReleases();
            string action = parameters?["action"]?.ToString();

            if (string.IsNullOrEmpty(action))
            {
                return new { error = "action is required (press, release, type, combo)" };
            }

            var keyboard = GetVirtualKeyboard();

            switch (action.ToLowerInvariant())
            {
                case "press":
                    return SimulateKeyPress(keyboard, parameters);

                case "release":
                    return SimulateKeyRelease(keyboard, parameters);

                case "type":
                    return SimulateTextInput(keyboard, parameters);

                case "combo":
                    return SimulateKeyCombo(keyboard, parameters);

                default:
                    return new { error = $"Unknown action: {action}" };
            }
        }

        /// <summary>
        /// Simulates mouse input
        /// </summary>
        public static object SimulateMouseInput(JObject parameters)
        {
            try
            {
                return HandleBatchedActions(parameters, HandleMouseAction, "mouse");
            }
            catch (Exception e)
            {
                BridgeLogger.LogError("InputSystemHandler", $"Error in SimulateMouseInput: {e.Message}");
                return new { error = $"Failed to simulate mouse input: {e.Message}" };
            }
        }

        private static object HandleMouseAction(JObject parameters)
        {
            EnsureStateChangeContext();
            ProcessScheduledReleases();
            string action = parameters?["action"]?.ToString();

            if (string.IsNullOrEmpty(action))
            {
                return new { error = "action is required (move, click, drag, scroll, button)" };
            }

            var mouse = GetOrCreateDevice<Mouse>("mouse");

            switch (action.ToLowerInvariant())
            {
                case "move":
                    return SimulateMouseMove(mouse, parameters);

                case "click":
                    return SimulateMouseClick(mouse, parameters);

                case "drag":
                    return SimulateMouseDrag(mouse, parameters);

                case "scroll":
                    return SimulateMouseScroll(mouse, parameters);

                case "button":
                    return SimulateMouseButton(mouse, parameters);

                default:
                    return new { error = $"Unknown action: {action}" };
            }
        }

        /// <summary>
        /// Simulates gamepad input
        /// </summary>
        public static object SimulateGamepadInput(JObject parameters)
        {
            try
            {
                return HandleBatchedActions(parameters, HandleGamepadAction, "gamepad");
            }
            catch (Exception e)
            {
                BridgeLogger.LogError("InputSystemHandler", $"Error in SimulateGamepadInput: {e.Message}");
                return new { error = $"Failed to simulate gamepad input: {e.Message}" };
            }
        }

        private static object HandleGamepadAction(JObject parameters)
        {
            EnsureStateChangeContext();
            ProcessScheduledReleases();
            string action = parameters?["action"]?.ToString();

            if (string.IsNullOrEmpty(action))
            {
                return new { error = "action is required (button, stick, trigger, dpad)" };
            }

            var gamepad = GetOrCreateDevice<Gamepad>("gamepad");

            switch (action.ToLowerInvariant())
            {
                case "button":
                    return SimulateGamepadButton(gamepad, parameters);

                case "stick":
                    return SimulateGamepadStick(gamepad, parameters);

                case "trigger":
                    return SimulateGamepadTrigger(gamepad, parameters);

                case "dpad":
                    return SimulateGamepadDPad(gamepad, parameters);

                default:
                    return new { error = $"Unknown action: {action}" };
            }
        }

        /// <summary>
        /// Simulates touch input
        /// </summary>
        public static object SimulateTouchInput(JObject parameters)
        {
            try
            {
                return HandleBatchedActions(parameters, HandleTouchAction, "touch");
            }
            catch (Exception e)
            {
                BridgeLogger.LogError("InputSystemHandler", $"Error in SimulateTouchInput: {e.Message}");
                return new { error = $"Failed to simulate touch input: {e.Message}" };
            }
        }

        private static object HandleTouchAction(JObject parameters)
        {
            EnsureSimulationUpdateContext();
            ProcessScheduledReleases();
            string action = parameters?["action"]?.ToString();

            if (string.IsNullOrEmpty(action))
            {
                return new { error = "action is required (tap, swipe, pinch, multi)" };
            }

            var touchscreen = GetOrCreateDevice<Touchscreen>("touchscreen");

            switch (action.ToLowerInvariant())
            {
                case "tap":
                    return SimulateTap(touchscreen, parameters);

                case "swipe":
                    return SimulateSwipe(touchscreen, parameters);

                case "pinch":
                    return SimulatePinch(touchscreen, parameters);

                case "multi":
                    return SimulateMultiTouch(touchscreen, parameters);

                default:
                    return new { error = $"Unknown action: {action}" };
            }
        }

        /// <summary>
        /// Creates a complex input sequence
        /// </summary>
        public static object CreateInputSequence(JObject parameters)
        {
            try
            {
                var sequence = parameters["sequence"]?.ToObject<JArray>();
                int delayBetween = parameters["delayBetween"]?.ToObject<int>() ?? 100;
                
                if (sequence == null || sequence.Count == 0)
                {
                    return new { error = "sequence is required and must not be empty" };
                }

                List<object> results = new List<object>();
                double startedAt = EditorApplication.timeSinceStartup;
                ProcessScheduledReleases();

                for (int index = 0; index < sequence.Count; index++)
                {
                    if (!(sequence[index] is JObject step))
                    {
                        results.Add(new
                        {
                            index,
                            success = false,
                            error = "Invalid sequence step format"
                        });
                        continue;
                    }

                    string inputType = step["type"]?.ToString();
                    var inputParams = step["params"] as JObject;
                    
                    if (string.IsNullOrEmpty(inputType) || inputParams == null)
                    {
                        results.Add(new
                        {
                            index,
                            type = inputType ?? string.Empty,
                            success = false,
                            error = "Invalid sequence step format"
                        });
                        continue;
                    }

                    object result;
                    switch (inputType.ToLowerInvariant())
                    {
                        case "keyboard":
                            result = SimulateKeyboardInput(inputParams);
                            break;
                        case "mouse":
                            result = SimulateMouseInput(inputParams);
                            break;
                        case "gamepad":
                            result = SimulateGamepadInput(inputParams);
                            break;
                        case "touch":
                            result = SimulateTouchInput(inputParams);
                            break;
                        default:
                            result = new { error = $"Unknown input type: {inputType}" };
                            break;
                    }

                    var resultToken = result == null ? JValue.CreateNull() : JToken.FromObject(result);
                    results.Add(new
                    {
                        index,
                        type = inputType,
                        success = resultToken["error"] == null,
                        result = resultToken
                    });

                    if (delayBetween > 0 && index < sequence.Count - 1)
                    {
                        WaitForMilliseconds(delayBetween);
                    }
                }

                ProcessScheduledReleases();
                bool success = results.All(r => !ResultHasError(r));
                int totalDurationMs = Mathf.Max(0, Mathf.RoundToInt((float)((EditorApplication.timeSinceStartup - startedAt) * 1000d)));

                return new
                {
                    success,
                    results = results,
                    totalSteps = sequence.Count,
                    delayBetween = delayBetween,
                    totalDurationMs = totalDurationMs
                };
            }
            catch (Exception e)
            {
                BridgeLogger.LogError("InputSystemHandler", $"Error in CreateInputSequence: {e.Message}");
                return new { error = $"Failed to create input sequence: {e.Message}" };
            }
        }

        /// <summary>
        /// Gets the current state of all input devices
        /// </summary>
        public static object GetCurrentInputState(JObject parameters)
        {
            try
            {
                ProcessScheduledReleases();
                var state = new
                {
                    simulationActive = isSimulationActive,
                    activeDevices = activeDevices.Keys.ToList(),
                    scheduledReleaseCount = scheduledReleases.Count,
                    keyboard = GetKeyboardState(),
                    mouse = GetMouseState(),
                    gamepad = GetGamepadState(),
                    touchscreen = GetTouchscreenState()
                };

                return state;
            }
            catch (Exception e)
            {
                BridgeLogger.LogError("InputSystemHandler", $"Error in GetCurrentInputState: {e.Message}");
                return new { error = $"Failed to get input state: {e.Message}" };
            }
        }

        #region Helper Methods

        /// <summary>
        /// Gets or creates the virtual keyboard device
        /// </summary>
        private static Keyboard GetVirtualKeyboard()
        {
            // Prefer any existing keyboard device (e.g., provided by tests)
            var existingKeyboard = InputSystem.devices
                .OfType<Keyboard>()
                .FirstOrDefault(k => k.added && !IsManagedVirtualKeyboard(k));
            if (existingKeyboard != null)
            {
                existingKeyboard.MakeCurrent();
                return existingKeyboard;
            }

            if (virtualKeyboard == null || !virtualKeyboard.added)
            {
                virtualKeyboard = InputSystem.devices
                    .OfType<Keyboard>()
                    .FirstOrDefault(k => k.added && IsManagedVirtualKeyboard(k));

                if (virtualKeyboard == null)
                {
                    virtualKeyboard = InputSystem.AddDevice<Keyboard>(VirtualKeyboardName);
                    BridgeLogger.Log("InputSystemHandler", "Created virtual keyboard device");
                }
            }

            virtualKeyboard.MakeCurrent();
            return virtualKeyboard;
        }

        private static bool IsManagedVirtualKeyboard(Keyboard keyboard)
        {
            if (keyboard == null || string.IsNullOrEmpty(keyboard.name))
            {
                return false;
            }

            return
                string.Equals(keyboard.name, VirtualKeyboardName, StringComparison.OrdinalIgnoreCase) ||
                string.Equals(keyboard.name, "VirtualKeyboard", StringComparison.OrdinalIgnoreCase);
        }

        /// <summary>
        /// Creates a KeyboardState with the currently pressed keys
        /// </summary>
        private static KeyboardState CreateKeyboardState()
        {
            // Convert HashSet to array for KeyboardState constructor
            var keysArray = new Key[pressedKeys.Count];
            pressedKeys.CopyTo(keysArray);
            return new KeyboardState(keysArray);
        }

        private static void ApplyStateChange<TState>(InputDevice device, TState state)
            where TState : struct
        {
            if (Application.isPlaying)
            {
                requestedDeviceStates[device] = state;
            }

            if (ShouldDeferStateChanges())
            {
                // wasPressedThisFrame / wasReleasedThisFrame compare the input update step in
                // which a button changed with the step of the frame that reads it. A change made
                // from the Editor loop belongs to no frame: the player loop starts another input
                // update before MonoBehaviour.Update runs, so game code polling those properties
                // would never see the press or the release. Make the change inside the player's
                // own update instead, where actions are notified as well.
                pendingStateChanges.Add(new PendingStateChange
                {
                    Device = device,
                    Apply = updateType => InputState.Change(device, state, updateType)
                });
                return;
            }

            EnsureSimulationUpdateContext();
            // Changes that are still waiting are older than this one.
            ApplyPendingStateChanges(GetSimulationUpdateType());
            InputState.Change(device, state, GetSimulationUpdateType());
        }

        /// <summary>
        /// Reads the state the next change to a device builds on.
        /// </summary>
        private static TState ReadDeviceState<TState>(InputDevice device)
            where TState : struct, IInputStateTypeInfo
        {
            if (Application.isPlaying && requestedDeviceStates.TryGetValue(device, out var requested) &&
                requested is TState requestedState)
            {
                return requestedState;
            }

            device.CopyState<TState>(out var state);
            return state;
        }

        private static bool ShouldDeferStateChanges()
        {
            // Fixed and manual update modes keep the immediate path: the game may not run
            // another input update for several frames, or at all.
            return Application.isPlaying &&
                InputSystem.settings.updateMode == InputSettings.UpdateMode.ProcessEventsInDynamicUpdate &&
                IsCalledFromEditorLoop();
        }

        private static bool IsCalledFromEditorLoop()
        {
            // Bridge commands and scheduled releases run from EditorApplication.update. The
            // current update type alone does not tell: it is not always Editor there. Callers
            // inside the player loop (a game script, a PlayMode test) keep the immediate path
            // and can read the state back in the same frame.
            return UnityCliBridge.Core.UnityCliBridge.IsProcessingCommandQueue || isHandlingEditorUpdate ||
                InputState.currentUpdateType == InputUpdateType.Editor;
        }

        private static void EnsureStateChangeContext()
        {
            if (!ShouldDeferStateChanges())
            {
                EnsureSimulationUpdateContext();
            }
        }

        private static void DeliverPendingStateChanges()
        {
            // An update forced by this handler is not a player frame; wait for the real one.
            if (isForcingPlayerUpdate || !Application.isPlaying)
            {
                return;
            }

            var updateType = InputState.currentUpdateType;
            if (updateType != InputUpdateType.Dynamic && updateType != InputUpdateType.Fixed &&
                updateType != InputUpdateType.Manual)
            {
                return;
            }

            ApplyPendingStateChanges(updateType);
        }

        private static void ApplyPendingStateChanges(InputUpdateType updateType)
        {
            if (pendingStateChanges.Count == 0)
            {
                return;
            }

            var changes = pendingStateChanges.ToArray();
            pendingStateChanges.Clear();
            foreach (var change in changes)
            {
                if (!change.Device.added)
                {
                    continue;
                }

                try
                {
                    change.Apply(updateType);
                }
                catch (Exception e)
                {
                    BridgeLogger.LogError("InputSystemHandler", $"Error applying simulated input state: {e.Message}");
                }
            }
        }

        private static void OnPendingStateChangesPlayModeChanged(PlayModeStateChange state)
        {
            pendingStateChanges.Clear();
            requestedDeviceStates.Clear();
        }

        private static void ApplyStateEvent(InputDevice device, InputEventPtr eventPtr)
        {
            EnsureSimulationUpdateContext();
            InputState.Change(device, eventPtr, GetSimulationUpdateType());
        }

        private static void EnsureSimulationUpdateContext()
        {
            // Passing Dynamic to Change selects the state buffer, but does not change
            // currentUpdateType. InputAction ignores notifications in Editor context.
            // Enter the game update before changing state so both press and release
            // reach action monitors, including releases scheduled by EditorApplication.
            if (Application.isPlaying && InputState.currentUpdateType == InputUpdateType.Editor)
            {
                FlushQueuedEvents();
            }
        }

        private static InputUpdateType GetSimulationUpdateType()
        {
            if (!Application.isPlaying)
                return default;

            switch (InputSystem.settings.updateMode)
            {
                case InputSettings.UpdateMode.ProcessEventsInFixedUpdate:
                    return InputUpdateType.Fixed;
                case InputSettings.UpdateMode.ProcessEventsManually:
                    return InputUpdateType.Manual;
                default:
                    return InputUpdateType.Dynamic;
            }
        }

        private static void FlushQueuedEvents()
        {
            if (Application.isPlaying && InputSystemUpdateWithType != null)
            {
                isForcingPlayerUpdate = true;
                try
                {
                    InputSystemUpdateWithType.Invoke(null, new object[] { GetSimulationUpdateType() });
                }
                finally
                {
                    isForcingPlayerUpdate = false;
                }

                return;
            }

            InputSystem.Update();
        }

        private static void FlushQueuedEventsInEditMode()
        {
            if (!Application.isPlaying)
            {
                InputSystem.Update();
            }
        }

        private static T GetOrCreateDevice<T>(string deviceName) where T : InputDevice
        {
            if (activeDevices.TryGetValue(deviceName, out var cachedDevice))
            {
                if (cachedDevice is T typed && typed.added)
                {
                    return typed;
                }

                activeDevices.Remove(deviceName);
            }

            T device = null;
            if (Application.isPlaying)
            {
                // The cache above is lost on a domain reload while the device stays in the
                // Input System, so look for the device before adding another one (#584).
                string virtualName = GetVirtualDeviceName<T>(deviceName);
                device = InputSystem.devices.OfType<T>()
                             .FirstOrDefault(d => d.added && IsVirtualDeviceNamed(d, virtualName))
                         ?? InputSystem.AddDevice<T>(virtualName);
                device.MakeCurrent();
            }

            if (device == null)
            {
                device = InputSystem.devices.OfType<T>().FirstOrDefault(d => d.added);
            }

            if (device == null)
            {
                device = InputSystem.AddDevice<T>();
            }

            activeDevices[deviceName] = device;
            return device;
        }

        private static string GetVirtualDeviceName<T>(string deviceName) where T : InputDevice
        {
            if (typeof(T) == typeof(Mouse))
            {
                return VirtualMouseName;
            }

            if (typeof(T) == typeof(Gamepad))
            {
                return VirtualGamepadName;
            }

            if (typeof(T) == typeof(Touchscreen))
            {
                return VirtualTouchscreenName;
            }

            return string.IsNullOrWhiteSpace(deviceName) ? typeof(T).Name : deviceName;
        }

        /// <summary>
        /// True for a device named <paramref name="virtualName"/>, including the numbered
        /// names ("UnityCliVirtualMouse1") the Input System gives to duplicates.
        /// </summary>
        private static bool IsVirtualDeviceNamed(InputDevice device, string virtualName)
        {
            string name = device?.name;
            if (string.IsNullOrEmpty(name) || !name.StartsWith(virtualName, StringComparison.Ordinal))
            {
                return false;
            }

            for (int i = virtualName.Length; i < name.Length; i++)
            {
                if (!char.IsDigit(name[i]))
                {
                    return false;
                }
            }

            return true;
        }

        /// <summary>
        /// Ends the simulated input of a Play session. The virtual mouse / gamepad /
        /// touchscreen exist only to feed the running game and would otherwise stay in the
        /// Input System (#584). Keyboard simulation writes to a keyboard that outlives the
        /// session, so its held keys are released instead (#596).
        /// </summary>
        private static void OnVirtualDevicesPlayModeChanged(PlayModeStateChange state)
        {
            if (state != PlayModeStateChange.ExitingPlayMode)
            {
                return;
            }

            // A hold that has not run out belongs to the session that is ending. Left in
            // place, it would release the same key or button in the next session.
            scheduledReleases.Clear();
            ReleaseHeldKeys();

            foreach (var device in InputSystem.devices.ToArray())
            {
                if ((device is Mouse && IsVirtualDeviceNamed(device, VirtualMouseName)) ||
                    (device is Gamepad && IsVirtualDeviceNamed(device, VirtualGamepadName)) ||
                    (device is Touchscreen && IsVirtualDeviceNamed(device, VirtualTouchscreenName)))
                {
                    InputSystem.RemoveDevice(device);
                }
            }
        }

        /// <summary>
        /// Releases every key the simulation holds down. While a key stays in pressedKeys,
        /// pressing it again changes nothing, so a key held when Play Mode ended could not
        /// be pressed in the next session until it was released by hand (#596).
        /// </summary>
        private static void ReleaseHeldKeys()
        {
            if (pressedKeys.Count == 0)
            {
                return;
            }

            pressedKeys.Clear();

            // Not through ApplyStateChange: it may wait for a player input update, and the
            // session can end before another one runs.
            pendingStateChanges.RemoveAll(change => change.Device is Keyboard);
            EnsureSimulationUpdateContext();
            foreach (var keyboard in InputSystem.devices.OfType<Keyboard>().Where(k => k.added).ToArray())
            {
                requestedDeviceStates.Remove(keyboard);
                InputState.Change(keyboard, CreateKeyboardState(), GetSimulationUpdateType());
            }
        }

        private static void OnDeviceChange(InputDevice device, InputDeviceChange change)
        {
            if (change == InputDeviceChange.Removed || change == InputDeviceChange.Disconnected)
            {
                foreach (var gesture in touchGestures.Where(g => g.Device == device && g.Started && !g.Released))
                    UpdateSimulatedTouch(gesture.Id, gesture.End, UnityEngine.InputSystem.TouchPhase.Canceled);
                touchGestures.RemoveAll(g => g.Device == device);
                pendingStateChanges.RemoveAll(change => change.Device == device);
                requestedDeviceStates.Remove(device);
                foreach (var key in activeDevices.Where(kvp => kvp.Value == device).Select(kvp => kvp.Key).ToList())
                {
                    activeDevices.Remove(key);
                }

                if (virtualKeyboard == device)
                {
                    virtualKeyboard = null;
                }

                if (device is Keyboard)
                {
                    pressedKeys.Clear();
                }
            }
        }

        private static object SimulateKeyPress(Keyboard keyboard, JObject parameters)
        {
            string keyName = parameters["key"]?.ToString();
            if (string.IsNullOrEmpty(keyName))
            {
                return new { error = "key is required" };
            }
            
            // Handle single character keys (w, a, s, d) by converting to uppercase
            if (keyName.Length == 1)
            {
                keyName = keyName.ToUpper();
            }
            
            if (!Enum.TryParse<Key>(keyName, true, out Key key))
            {
                return new { error = $"Invalid key: {keyName}" };
            }
            
            // Add key to pressed keys set
            if (pressedKeys.Add(key))
            {
                BridgeLogger.Log("InputSystemHandler", $"Simulating key press: {keyName} ({keyboard.name})");
                
                // Create new keyboard state with all pressed keys
                var keyboardState = CreateKeyboardState();
                
                ApplyStateChange(keyboard, keyboardState);

                if (TryGetHoldSeconds(parameters, out double holdSeconds))
                {
                    ScheduleRelease(holdSeconds, () =>
                    {
                        var releaseParams = new JObject
                        {
                            ["key"] = keyName
                        };
                        SimulateKeyRelease(GetVirtualKeyboard(), releaseParams);
                    });
                }
            }
            
            return new
            {
                success = true,
                action = "press",
                key = keyName,
                message = $"Key {keyName} pressed"
            };
        }

        private static object SimulateKeyRelease(Keyboard keyboard, JObject parameters)
        {
            string keyName = parameters["key"]?.ToString();
            if (string.IsNullOrEmpty(keyName))
            {
                return new { error = "key is required" };
            }
            
            // Handle single character keys (w, a, s, d) by converting to uppercase
            if (keyName.Length == 1)
            {
                keyName = keyName.ToUpper();
            }
            
            if (!Enum.TryParse<Key>(keyName, true, out Key key))
            {
                return new { error = $"Invalid key: {keyName}" };
            }
            
            // Remove key from pressed keys set
            if (pressedKeys.Remove(key))
            {
                BridgeLogger.Log("InputSystemHandler", $"Simulating key release: {keyName} ({keyboard.name})");
                
                // Create new keyboard state with remaining pressed keys
                var keyboardState = CreateKeyboardState();
                
                ApplyStateChange(keyboard, keyboardState);
            }
            
            return new
            {
                success = true,
                action = "release",
                key = keyName,
                message = $"Key {keyName} released"
            };
        }

        private static object SimulateTextInput(Keyboard keyboard, JObject parameters)
        {
            string text = parameters["text"]?.ToString();
            if (string.IsNullOrEmpty(text))
            {
                return new { error = "text is required" };
            }
            
            BridgeLogger.Log("InputSystemHandler", $"Simulating text input: \"{text}\" ({keyboard.name})");
            simulatedTypedText = text;
            
            // Use QueueTextEvent for text input (better for UI/TMP)
            foreach (char c in text)
            {
                InputSystem.QueueTextEvent(keyboard, c);
            }
            
            FlushQueuedEvents();
            
            return new
            {
                success = true,
                action = "type",
                text = text,
                message = $"Typed: {text}"
            };
        }

        private static object SimulateKeyCombo(Keyboard keyboard, JObject parameters)
        {
            var keys = parameters["keys"]?.ToObject<string[]>();
            if (keys == null || keys.Length == 0)
            {
                return new { error = "keys array is required" };
            }
            
            BridgeLogger.Log("InputSystemHandler", $"Simulating key combo: {string.Join("+", keys)} ({keyboard.name})");
            
            var normalizedKeys = new List<string>();

            // Press all keys
            foreach (string keyName in keys)
            {
                var actualKeyName = keyName.Length == 1 ? keyName.ToUpper() : keyName;
                if (Enum.TryParse<Key>(actualKeyName, true, out Key key))
                {
                    pressedKeys.Add(key);
                    normalizedKeys.Add(actualKeyName);
                }
            }
            
            var keyboardState = CreateKeyboardState();
            ApplyStateChange(keyboard, keyboardState);

            if (TryGetHoldSeconds(parameters, out double holdSeconds))
            {
                ScheduleRelease(holdSeconds, () =>
                {
                    foreach (string keyName in normalizedKeys)
                    {
                        var releaseParams = new JObject
                        {
                            ["key"] = keyName
                        };
                        SimulateKeyRelease(GetVirtualKeyboard(), releaseParams);
                    }
                });
            }
            else
            {
                foreach (string keyName in normalizedKeys)
                {
                    if (Enum.TryParse<Key>(keyName, true, out Key key))
                    {
                        pressedKeys.Remove(key);
                    }
                }

                keyboardState = CreateKeyboardState();
                ApplyStateChange(keyboard, keyboardState);
            }
            
            return new
            {
                success = true,
                action = "combo",
                keys = keys,
                message = $"Key combo: {string.Join("+", keys)}"
            };
        }

        private static object SimulateMouseMove(Mouse mouse, JObject parameters)
        {
            float x = parameters["x"]?.ToObject<float>() ?? 0;
            float y = parameters["y"]?.ToObject<float>() ?? 0;
            bool absolute = parameters["absolute"]?.ToObject<bool>() ?? true;
            
            Vector2 position = new Vector2(x, y);

            var mouseState = ReadDeviceState<MouseState>(mouse);
            if (absolute)
            {
                mouseState.position = position;
                mouseState.delta = Vector2.zero;
            }
            else
            {
                mouseState.delta = position;
                mouseState.position += position;
            }

            simulatedMousePosition = mouseState.position;
            ApplyStateChange(mouse, mouseState);
            
            return new
            {
                success = true,
                action = "move",
                position = new { x, y },
                absolute = absolute,
                message = $"Mouse moved to ({x}, {y})"
            };
        }

        private static object SimulateMouseClick(Mouse mouse, JObject parameters)
        {
            string button = parameters["button"]?.ToString() ?? "left";
            int clickCount = parameters["clickCount"]?.ToObject<int>() ?? 1;

            if (!TryParseMouseButton(button, out var mouseButton))
            {
                return new { error = $"Invalid mouse button: {button}" };
            }

            for (int i = 0; i < clickCount; i++)
            {
                var pressState = ReadDeviceState<MouseState>(mouse);
                pressState = pressState.WithButton(mouseButton, true);
                ApplyMouseButtonSnapshot(mouseButton, true);
                ApplyStateChange(mouse, pressState);

                var releaseState = ReadDeviceState<MouseState>(mouse);
                releaseState = releaseState.WithButton(mouseButton, false);
                ApplyMouseButtonSnapshot(mouseButton, false);
                ApplyStateChange(mouse, releaseState);
            }
            
            return new
            {
                success = true,
                action = "click",
                button = button,
                clickCount = clickCount,
                message = $"Mouse {button} clicked {clickCount} time(s)"
            };
        }

        private static object SimulateMouseButton(Mouse mouse, JObject parameters)
        {
            string button = parameters["button"]?.ToString() ?? "left";
            string action = parameters["buttonAction"]?.ToString() ?? "press";

            if (!TryParseMouseButton(button, out var mouseButton))
            {
                return new { error = $"Invalid mouse button: {button}" };
            }

            float value = string.Equals(action, "release", StringComparison.OrdinalIgnoreCase) ? 0.0f : 1.0f;
            var mouseState = ReadDeviceState<MouseState>(mouse);
            mouseState = mouseState.WithButton(mouseButton, value > 0f);
            ApplyMouseButtonSnapshot(mouseButton, value > 0f);
            ApplyStateChange(mouse, mouseState);

            if (!string.Equals(action, "release", StringComparison.OrdinalIgnoreCase) && TryGetHoldSeconds(parameters, out double holdSeconds))
            {
                ScheduleRelease(holdSeconds, () =>
                {
                    var releaseParams = new JObject
                    {
                        ["button"] = button,
                        ["buttonAction"] = "release"
                    };
                    SimulateMouseButton(GetOrCreateDevice<Mouse>("mouse"), releaseParams);
                });
            }

            return new
            {
                success = true,
                action = action,
                button,
                buttonAction = action,
                message = $"Mouse {button} {action}d"
            };
        }

        private static object SimulateMouseDrag(Mouse mouse, JObject parameters)
        {
            float startX = parameters["startX"]?.ToObject<float>() ?? 0;
            float startY = parameters["startY"]?.ToObject<float>() ?? 0;
            float endX = parameters["endX"]?.ToObject<float>() ?? 0;
            float endY = parameters["endY"]?.ToObject<float>() ?? 0;
            string button = parameters["button"]?.ToString() ?? "left";

            if (!TryParseMouseButton(button, out var mouseButton))
            {
                return new { error = $"Invalid mouse button: {button}" };
            }

            var startState = ReadDeviceState<MouseState>(mouse);
            startState.position = new Vector2(startX, startY);
            startState.delta = Vector2.zero;
            simulatedMousePosition = startState.position;
            ApplyStateChange(mouse, startState);

            var pressState = ReadDeviceState<MouseState>(mouse);
            pressState = pressState.WithButton(mouseButton, true);
            ApplyMouseButtonSnapshot(mouseButton, true);
            ApplyStateChange(mouse, pressState);

            var dragState = ReadDeviceState<MouseState>(mouse);
            dragState.delta = new Vector2(endX - startX, endY - startY);
            dragState.position = new Vector2(endX, endY);
            simulatedMousePosition = dragState.position;
            ApplyStateChange(mouse, dragState);

            var releaseState = ReadDeviceState<MouseState>(mouse);
            releaseState = releaseState.WithButton(mouseButton, false);
            ApplyMouseButtonSnapshot(mouseButton, false);
            ApplyStateChange(mouse, releaseState);
            
            return new
            {
                success = true,
                action = "drag",
                start = new { x = startX, y = startY },
                end = new { x = endX, y = endY },
                button = button,
                message = $"Mouse dragged from ({startX}, {startY}) to ({endX}, {endY})"
            };
        }

        private static object SimulateMouseScroll(Mouse mouse, JObject parameters)
        {
            float deltaX = parameters["deltaX"]?.ToObject<float>() ?? 0;
            float deltaY = parameters["deltaY"]?.ToObject<float>() ?? 0;

            var mouseState = ReadDeviceState<MouseState>(mouse);
            mouseState.scroll = new Vector2(deltaX, deltaY);
            simulatedMouseScroll = mouseState.scroll;
            ApplyStateChange(mouse, mouseState);
            
            return new
            {
                success = true,
                action = "scroll",
                delta = new { x = deltaX, y = deltaY },
                message = $"Mouse scrolled by ({deltaX}, {deltaY})"
            };
        }

        private static ButtonControl GetMouseButton(Mouse mouse, string button)
        {
            switch (button.ToLower())
            {
                case "left":
                    return mouse.leftButton;
                case "right":
                    return mouse.rightButton;
                case "middle":
                    return mouse.middleButton;
                default:
                    return null;
            }
        }

        private static bool TryParseMouseButton(string button, out MouseButton mouseButton)
        {
            mouseButton = MouseButton.Left;
            switch ((button ?? string.Empty).ToLowerInvariant())
            {
                case "left":
                    mouseButton = MouseButton.Left;
                    return true;
                case "right":
                    mouseButton = MouseButton.Right;
                    return true;
                case "middle":
                    mouseButton = MouseButton.Middle;
                    return true;
                case "forward":
                    mouseButton = MouseButton.Forward;
                    return true;
                case "back":
                    mouseButton = MouseButton.Back;
                    return true;
                default:
                    return false;
            }
        }

        private static object SimulateGamepadButton(Gamepad gamepad, JObject parameters)
        {
            string buttonName = parameters["button"]?.ToString();
            string action = parameters["buttonAction"]?.ToString() ?? "press";
            
            if (string.IsNullOrEmpty(buttonName))
            {
                return new { error = "button is required" };
            }
            
            ButtonControl button = GetGamepadButton(gamepad, buttonName);
            if (button == null)
            {
                return new { error = $"Invalid gamepad button: {buttonName}" };
            }
            
            bool pressed = !string.Equals(action, "release", StringComparison.OrdinalIgnoreCase);
            var gamepadState = ReadDeviceState<GamepadState>(gamepad);
            if (TryParseGamepadButton(buttonName, out var gamepadButton))
            {
                gamepadState = gamepadState.WithButton(gamepadButton, pressed);
                ApplyGamepadButtonSnapshot(gamepadButton, pressed);
            }
            else
            {
                return new { error = $"Invalid gamepad button: {buttonName}" };
            }

            ApplyStateChange(gamepad, gamepadState);

            if (!string.Equals(action, "release", StringComparison.OrdinalIgnoreCase) && TryGetHoldSeconds(parameters, out double holdSeconds))
            {
                ScheduleRelease(holdSeconds, () =>
                {
                    var releaseParams = new JObject
                    {
                        ["button"] = buttonName,
                        ["buttonAction"] = "release"
                    };
                    SimulateGamepadButton(GetOrCreateDevice<Gamepad>("gamepad"), releaseParams);
                });
            }
            
            return new
            {
                success = true,
                action = action,
                button = buttonName,
                message = $"Gamepad button {buttonName} {action}d"
            };
        }

        private static object SimulateGamepadStick(Gamepad gamepad, JObject parameters)
        {
            string stick = parameters["stick"]?.ToString() ?? "left";
            float x = Mathf.Clamp(parameters["x"]?.ToObject<float>() ?? 0, -1f, 1f);
            float y = Mathf.Clamp(parameters["y"]?.ToObject<float>() ?? 0, -1f, 1f);

            // Inputs target the processed individual axes, not the radially processed vector.
            // Axis and stick processors read the same raw state independently; do not invert both.
            Vector2 desired = new Vector2(x, y);
            Vector2 raw = ApplyAxisDeadzoneInverse(desired);

            var state = ReadDeviceState<GamepadState>(gamepad);
            if (stick == "left")
            {
                state.leftStick = raw;
                simulatedGamepadLeftStick = new Vector2(x, y);
            }
            else
            {
                state.rightStick = raw;
                simulatedGamepadRightStick = new Vector2(x, y);
            }

            ApplyStateChange(gamepad, state);

            if (TryGetHoldSeconds(parameters, out double holdSeconds))
            {
                ScheduleRelease(holdSeconds, () =>
                {
                    var releaseParams = new JObject
                    {
                        ["stick"] = stick,
                        ["x"] = 0,
                        ["y"] = 0
                    };
                    SimulateGamepadStick(GetOrCreateDevice<Gamepad>("gamepad"), releaseParams);
                });
            }

            return new
            {
                success = true,
                action = "stick",
                stick = stick,
                value = new { x, y },
                message = $"Gamepad {stick} stick set to ({x}, {y})"
            };
        }

        private static Vector2 ApplyAxisDeadzoneInverse(Vector2 desired)
        {
            float axisMin = InputSystem.settings.defaultDeadzoneMin;
            float axisMax = InputSystem.settings.defaultDeadzoneMax;

            float InverseComponent(float v)
            {
                var sign = Mathf.Sign(v);
                var magnitude = Mathf.Abs(v);
                if (magnitude <= 0f)
                {
                    return 0f;
                }
                var raw = magnitude * (axisMax - axisMin) + axisMin;
                return sign * Mathf.Clamp(raw, 0f, 1f);
            }

            return new Vector2(InverseComponent(desired.x), InverseComponent(desired.y));
        }

        private static object SimulateGamepadTrigger(Gamepad gamepad, JObject parameters)
        {
            string trigger = parameters["trigger"]?.ToString() ?? "left";
            float value = parameters["value"]?.ToObject<float>() ?? 0;
            
            value = Mathf.Clamp01(value);

            var gamepadState = ReadDeviceState<GamepadState>(gamepad);
            if (trigger == "left")
            {
                gamepadState.leftTrigger = value;
                simulatedGamepadLeftTrigger = value;
            }
            else
            {
                gamepadState.rightTrigger = value;
                simulatedGamepadRightTrigger = value;
            }

            ApplyStateChange(gamepad, gamepadState);

            if (value > 0f && TryGetHoldSeconds(parameters, out double holdSeconds))
            {
                ScheduleRelease(holdSeconds, () =>
                {
                    var releaseParams = new JObject
                    {
                        ["trigger"] = trigger,
                        ["value"] = 0f
                    };
                    SimulateGamepadTrigger(GetOrCreateDevice<Gamepad>("gamepad"), releaseParams);
                });
            }
            
            return new
            {
                success = true,
                action = "trigger",
                trigger = trigger,
                value = value,
                message = $"Gamepad {trigger} trigger set to {value}"
            };
        }

        private static object SimulateGamepadDPad(Gamepad gamepad, JObject parameters)
        {
            string direction = parameters["direction"]?.ToString();
            
            if (string.IsNullOrEmpty(direction))
            {
                return new { error = "direction is required" };
            }
            
            Vector2 value = Vector2.zero;
            switch (direction.ToLower())
            {
                case "up":
                    value = Vector2.up;
                    break;
                case "down":
                    value = Vector2.down;
                    break;
                case "left":
                    value = Vector2.left;
                    break;
                case "right":
                    value = Vector2.right;
                    break;
                case "none":
                    value = Vector2.zero;
                    break;
                default:
                    return new { error = $"Invalid direction: {direction}" };
            }
            
            var gamepadState = ReadDeviceState<GamepadState>(gamepad);
            gamepadState = gamepadState
                .WithButton(GamepadButton.DpadUp, false)
                .WithButton(GamepadButton.DpadDown, false)
                .WithButton(GamepadButton.DpadLeft, false)
                .WithButton(GamepadButton.DpadRight, false);

            switch (direction.ToLowerInvariant())
            {
                case "up":
                    gamepadState = gamepadState.WithButton(GamepadButton.DpadUp, true);
                    simulatedGamepadDpad = Vector2.up;
                    break;
                case "down":
                    gamepadState = gamepadState.WithButton(GamepadButton.DpadDown, true);
                    simulatedGamepadDpad = Vector2.down;
                    break;
                case "left":
                    gamepadState = gamepadState.WithButton(GamepadButton.DpadLeft, true);
                    simulatedGamepadDpad = Vector2.left;
                    break;
                case "right":
                    gamepadState = gamepadState.WithButton(GamepadButton.DpadRight, true);
                    simulatedGamepadDpad = Vector2.right;
                    break;
                case "none":
                    simulatedGamepadDpad = Vector2.zero;
                    break;
            }

            ApplyStateChange(gamepad, gamepadState);

            if (!string.Equals(direction, "none", StringComparison.OrdinalIgnoreCase) && TryGetHoldSeconds(parameters, out double holdSeconds))
            {
                ScheduleRelease(holdSeconds, () =>
                {
                    var releaseParams = new JObject
                    {
                        ["direction"] = "none"
                    };
                    SimulateGamepadDPad(GetOrCreateDevice<Gamepad>("gamepad"), releaseParams);
                });
            }
            
            return new
            {
                success = true,
                action = "dpad",
                direction = direction,
                message = $"Gamepad D-Pad {direction}"
            };
        }

        private static object SimulateTap(Touchscreen touchscreen, JObject parameters)
        {
            float x = parameters["x"]?.ToObject<float>() ?? 0;
            float y = parameters["y"]?.ToObject<float>() ?? 0;
            int touchId = parameters["touchId"]?.ToObject<int>() ?? 0;
            
            TryGetHoldSeconds(parameters, out double holdSeconds);
            EnqueueTouchGesture(touchscreen, touchId, new Vector2(x, y), new Vector2(x, y),
                Math.Max(0, holdSeconds), false);
            
            return new
            {
                success = true,
                action = "tap",
                position = new { x, y },
                touchId = touchId,
                message = $"Tap at ({x}, {y})"
            };
        }

        private static object SimulateSwipe(Touchscreen touchscreen, JObject parameters)
        {
            float startX = parameters["startX"]?.ToObject<float>() ?? 0;
            float startY = parameters["startY"]?.ToObject<float>() ?? 0;
            float endX = parameters["endX"]?.ToObject<float>() ?? 0;
            float endY = parameters["endY"]?.ToObject<float>() ?? 0;
            int duration = parameters["duration"]?.ToObject<int>() ?? 500;
            int touchId = parameters["touchId"]?.ToObject<int>() ?? 0;
            
            EnqueueTouchGesture(touchscreen, touchId, new Vector2(startX, startY), new Vector2(endX, endY),
                Math.Max(0, duration) / 1000d, true);
            
            return new
            {
                success = true,
                action = "swipe",
                start = new { x = startX, y = startY },
                end = new { x = endX, y = endY },
                duration = duration,
                touchId = touchId,
                message = $"Swipe from ({startX}, {startY}) to ({endX}, {endY})"
            };
        }

        private static void EnqueueTouchGesture(Touchscreen device, int id, Vector2 start, Vector2 end,
            double duration, bool swipe)
        {
            if (id < 0 || id >= device.touches.Count)
                throw new ArgumentOutOfRangeException(nameof(id), "touchId is outside the touchscreen range");
            if (double.IsNaN(duration) || double.IsInfinity(duration))
                throw new ArgumentOutOfRangeException(nameof(duration), "Touch duration must be finite");

            touchGestures.Add(new TouchGesture
            {
                Device = device, Id = id, Start = start, End = end, Duration = duration, Swipe = swipe
            });
        }

        private static void ProcessTouchGestures()
        {
            if (touchGestures.Count == 0)
                return;

            // Queue into the natural player input update; never pump InputSystem.Update recursively.
            var updateType = InputState.currentUpdateType;
            if (Application.isPlaying)
            {
                if (updateType == InputUpdateType.Editor || updateType == InputUpdateType.BeforeRender ||
                    Time.frameCount == lastTouchUpdateFrame)
                    return;
                lastTouchUpdateFrame = Time.frameCount;
            }
            else if (updateType != InputUpdateType.Editor)
                return;

            double now = EditorApplication.timeSinceStartup;
            var occupied = new HashSet<int>();
            for (int i = 0; i < touchGestures.Count;)
            {
                var gesture = touchGestures[i];
                if (!gesture.Device.added)
                {
                    touchGestures.RemoveAt(i);
                    continue;
                }
                // A released gesture retains its turn for this update, so a queued gesture
                // cannot overwrite Ended before the game has observed the release.
                if (!occupied.Add(gesture.Id))
                {
                    i++;
                    continue;
                }
                if (gesture.Released)
                {
                    touchGestures.RemoveAt(i);
                    continue;
                }

                if (!gesture.Started)
                {
                    gesture.Started = true;
                    gesture.StartedAt = now;
                    QueueGestureTouch(gesture, gesture.Start, UnityEngine.InputSystem.TouchPhase.Began);
                }
                else if (gesture.AtEndpoint || (!gesture.Swipe && now - gesture.StartedAt >= gesture.Duration))
                {
                    QueueGestureTouch(gesture, gesture.End, UnityEngine.InputSystem.TouchPhase.Ended);
                    gesture.Released = true;
                }
                else if (gesture.Swipe)
                {
                    float progress = gesture.Duration <= 0 ? 1 : Mathf.Clamp01((float)((now - gesture.StartedAt) / gesture.Duration));
                    QueueGestureTouch(gesture, Vector2.Lerp(gesture.Start, gesture.End, progress), UnityEngine.InputSystem.TouchPhase.Moved);
                    gesture.AtEndpoint = progress >= 1;
                }
                i++;
            }
        }

        private static void QueueGestureTouch(TouchGesture gesture, Vector2 position, UnityEngine.InputSystem.TouchPhase phase)
        {
            // Native touch processing supplies press, primaryTouch, delta and start state.
            // CLI ids remain zero-based; Input System requires nonzero touch identifiers.
            InputSystem.QueueStateEvent(gesture.Device, new TouchState
            {
                touchId = gesture.Id + 1, position = position, phase = phase
            });
            UpdateSimulatedTouch(gesture.Id, position, phase);
        }

        private static void OnTouchPlayModeChanged(PlayModeStateChange state)
        {
            if (state != PlayModeStateChange.ExitingPlayMode && state != PlayModeStateChange.ExitingEditMode)
                return;
            foreach (var gesture in touchGestures)
                if (gesture.Started && !gesture.Released && gesture.Device.added)
                    QueueGestureTouch(gesture, gesture.End, UnityEngine.InputSystem.TouchPhase.Canceled);
            touchGestures.Clear();
            lastTouchUpdateFrame = -1;
        }

        private static object SimulatePinch(Touchscreen touchscreen, JObject parameters)
        {
            float centerX = parameters["centerX"]?.ToObject<float>() ?? Screen.width / 2;
            float centerY = parameters["centerY"]?.ToObject<float>() ?? Screen.height / 2;
            float startDistance = parameters["startDistance"]?.ToObject<float>() ?? 100;
            float endDistance = parameters["endDistance"]?.ToObject<float>() ?? 200;
            
            // Simulate two-finger pinch
            var touch1 = touchscreen.touches[0];
            var touch2 = touchscreen.touches[1];
            
            // Calculate positions
            Vector2 center = new Vector2(centerX, centerY);
            Vector2 offset1Start = new Vector2(startDistance / 2, 0);
            Vector2 offset2Start = new Vector2(-startDistance / 2, 0);
            Vector2 offset1End = new Vector2(endDistance / 2, 0);
            Vector2 offset2End = new Vector2(-endDistance / 2, 0);
            
            using (StateEvent.From(touchscreen, out var beginEvent))
            {
                touch1.position.WriteValueIntoEvent(center + offset1Start, beginEvent);
                touch1.phase.WriteValueIntoEvent(UnityEngine.InputSystem.TouchPhase.Began, beginEvent);
                
                touch2.position.WriteValueIntoEvent(center + offset2Start, beginEvent);
                touch2.phase.WriteValueIntoEvent(UnityEngine.InputSystem.TouchPhase.Began, beginEvent);
                
                ApplyStateEvent(touchscreen, beginEvent);
            }
            UpdateSimulatedTouch(0, center + offset1Start, UnityEngine.InputSystem.TouchPhase.Began);
            UpdateSimulatedTouch(1, center + offset2Start, UnityEngine.InputSystem.TouchPhase.Began);
            
            using (StateEvent.From(touchscreen, out var moveEvent))
            {
                touch1.position.WriteValueIntoEvent(center + offset1End, moveEvent);
                touch1.phase.WriteValueIntoEvent(UnityEngine.InputSystem.TouchPhase.Moved, moveEvent);
                
                touch2.position.WriteValueIntoEvent(center + offset2End, moveEvent);
                touch2.phase.WriteValueIntoEvent(UnityEngine.InputSystem.TouchPhase.Moved, moveEvent);
                
                ApplyStateEvent(touchscreen, moveEvent);
            }
            UpdateSimulatedTouch(0, center + offset1End, UnityEngine.InputSystem.TouchPhase.Moved);
            UpdateSimulatedTouch(1, center + offset2End, UnityEngine.InputSystem.TouchPhase.Moved);
            
            using (StateEvent.From(touchscreen, out var endEvent))
            {
                touch1.position.WriteValueIntoEvent(center + offset1End, endEvent);
                touch1.phase.WriteValueIntoEvent(UnityEngine.InputSystem.TouchPhase.Ended, endEvent);
                
                touch2.position.WriteValueIntoEvent(center + offset2End, endEvent);
                touch2.phase.WriteValueIntoEvent(UnityEngine.InputSystem.TouchPhase.Ended, endEvent);
                
                ApplyStateEvent(touchscreen, endEvent);
            }
            UpdateSimulatedTouch(0, center + offset1End, UnityEngine.InputSystem.TouchPhase.Ended);
            UpdateSimulatedTouch(1, center + offset2End, UnityEngine.InputSystem.TouchPhase.Ended);
            
            return new
            {
                success = true,
                action = "pinch",
                center = new { x = centerX, y = centerY },
                startDistance = startDistance,
                endDistance = endDistance,
                message = $"Pinch gesture from {startDistance} to {endDistance}"
            };
        }

        private static object SimulateMultiTouch(Touchscreen touchscreen, JObject parameters)
        {
            var touches = parameters["touches"]?.ToObject<JArray>();
            
            if (touches == null || touches.Count == 0)
            {
                return new { error = "touches array is required" };
            }
            
            List<object> results = new List<object>();
            
            for (int i = 0; i < touches.Count && i < touchscreen.touches.Count; i++)
            {
                var touchData = touches[i] as JObject;
                if (touchData != null)
                {
                    float x = touchData["x"]?.ToObject<float>() ?? 0;
                    float y = touchData["y"]?.ToObject<float>() ?? 0;
                    string phase = touchData["phase"]?.ToString() ?? "tap";
                    
                    var touch = touchscreen.touches[i];
                    
                    using (StateEvent.From(touchscreen, out var eventPtr))
                    {
                        touch.position.WriteValueIntoEvent(new Vector2(x, y), eventPtr);
                        
                        UnityEngine.InputSystem.TouchPhase touchPhase;
                        switch (phase.ToLower())
                        {
                            case "began":
                                touchPhase = UnityEngine.InputSystem.TouchPhase.Began;
                                // Note: isInProgress is automatically handled by the Input System based on phase
                                break;
                            case "moved":
                                touchPhase = UnityEngine.InputSystem.TouchPhase.Moved;
                                break;
                            case "ended":
                                touchPhase = UnityEngine.InputSystem.TouchPhase.Ended;
                                // Note: isInProgress is automatically handled by the Input System based on phase
                                break;
                            default:
                                touchPhase = UnityEngine.InputSystem.TouchPhase.Stationary;
                                break;
                        }
                        
                        touch.phase.WriteValueIntoEvent(touchPhase, eventPtr);
                        ApplyStateEvent(touchscreen, eventPtr);
                        UpdateSimulatedTouch(i, new Vector2(x, y), touchPhase);
                    }
                    
                    results.Add(new
                    {
                        touchId = i,
                        position = new { x, y },
                        phase = phase
                    });
                }
            }
            
            return new
            {
                success = true,
                action = "multi",
                touches = results,
                message = $"Multi-touch with {results.Count} touches"
            };
        }

        private static Key CharToKey(char c)
        {
            // Simple character to key mapping
            if (char.IsLetter(c))
            {
                string keyName = char.ToUpper(c).ToString();
                if (Enum.TryParse<Key>(keyName, out Key key))
                {
                    return key;
                }
            }
            else if (char.IsDigit(c))
            {
                string keyName = "Digit" + c;
                if (Enum.TryParse<Key>(keyName, out Key key))
                {
                    return key;
                }
            }
            else
            {
                switch (c)
                {
                    case ' ':
                        return Key.Space;
                    case '.':
                        return Key.Period;
                    case ',':
                        return Key.Comma;
                    case ';':
                        return Key.Semicolon;
                    case '/':
                        return Key.Slash;
                    case '\\':
                        return Key.Backslash;
                    case '-':
                        return Key.Minus;
                    case '=':
                        return Key.Equals;
                    case '\n':
                        return Key.Enter;
                    case '\t':
                        return Key.Tab;
                }
            }
            
            return Key.None;
        }

        private static object HandleBatchedActions(JObject parameters, Func<JObject, object> handler, string actionLabel)
        {
            var actionsArray = parameters?["actions"] as JArray;
            if (actionsArray == null || actionsArray.Count == 0)
            {
                ProcessScheduledReleases();
                return handler(parameters);
            }

            var results = new List<object>();
            foreach (var actionToken in actionsArray)
            {
                ProcessScheduledReleases();
                if (actionToken is JObject actionParams)
                {
                    results.Add(handler(actionParams));
                }
                else
                {
                    results.Add(new { error = $"Each {actionLabel} action entry must be an object" });
                }
            }

            bool success = results.All(r => !ResultHasError(r));

            return new
            {
                success,
                totalActions = results.Count,
                results
            };
        }

        private static bool ResultHasError(object result)
        {
            if (result == null)
            {
                return true;
            }

            try
            {
                var token = JToken.FromObject(result);
                return token?["error"] != null;
            }
            catch
            {
                return true;
            }
        }

        private static bool TryGetHoldSeconds(JObject parameters, out double seconds)
        {
            seconds = 0;
            if (parameters == null)
            {
                return false;
            }

            var holdToken = parameters["holdSeconds"];
            if (holdToken == null)
            {
                return false;
            }

            double parsed;
            try
            {
                parsed = holdToken.ToObject<double>();
            }
            catch
            {
                return false;
            }

            if (parsed <= 0)
            {
                return false;
            }

            seconds = parsed;
            return true;
        }

        private static void ScheduleRelease(double delaySeconds, Action releaseAction)
        {
            if (delaySeconds <= 0 || releaseAction == null)
            {
                return;
            }

            scheduledReleases.Add(new ScheduledRelease
            {
                ReleaseTime = EditorApplication.timeSinceStartup + delaySeconds,
                MinimumFrame = Application.isPlaying ? Time.frameCount + 1 : 0,
                Callback = releaseAction
            });
        }

        private static void WaitForMilliseconds(int delayMs)
        {
            if (delayMs <= 0)
            {
                ProcessScheduledReleases();
                return;
            }

            double target = EditorApplication.timeSinceStartup + (delayMs / 1000.0d);
            while (EditorApplication.timeSinceStartup < target)
            {
                ProcessScheduledReleases();

                int remainingMs = Mathf.Max(1, Mathf.CeilToInt((float)((target - EditorApplication.timeSinceStartup) * 1000d)));
                Thread.Sleep(Math.Min(remainingMs, 5));
            }

            ProcessScheduledReleases();
        }

        private static void ProcessScheduledReleasesOnEditorUpdate()
        {
            isHandlingEditorUpdate = true;
            try
            {
                ProcessScheduledReleases();
            }
            finally
            {
                isHandlingEditorUpdate = false;
            }
        }

        private static void ProcessScheduledReleases()
        {
            if (scheduledReleases.Count == 0)
            {
                return;
            }

            double now = EditorApplication.timeSinceStartup;
            for (int i = scheduledReleases.Count - 1; i >= 0; i--)
            {
                if (Application.isPlaying && Time.frameCount < scheduledReleases[i].MinimumFrame)
                {
                    continue;
                }

                // Frame counts cannot bound a duration: fast player loops would
                // release the input before holdSeconds has actually elapsed.
                if (now >= scheduledReleases[i].ReleaseTime)
                {
                    try
                    {
                        // Release callbacks also read device state before changing it.
                        EnsureStateChangeContext();
                        scheduledReleases[i].Callback?.Invoke();
                    }
                    catch (Exception e)
                    {
                        BridgeLogger.LogError("InputSystemHandler", $"Error executing scheduled release: {e.Message}");
                    }

                    scheduledReleases.RemoveAt(i);
                }
            }
        }

        private static ButtonControl GetGamepadButton(Gamepad gamepad, string buttonName)
        {
            switch (buttonName.ToLower())
            {
                case "a":
                case "cross":
                    return gamepad.buttonSouth;
                case "b":
                case "circle":
                    return gamepad.buttonEast;
                case "x":
                case "square":
                    return gamepad.buttonWest;
                case "y":
                case "triangle":
                    return gamepad.buttonNorth;
                case "start":
                    return gamepad.startButton;
                case "select":
                    return gamepad.selectButton;
                case "leftshoulder":
                case "l1":
                    return gamepad.leftShoulder;
                case "rightshoulder":
                case "r1":
                    return gamepad.rightShoulder;
                case "leftstick":
                case "l3":
                    return gamepad.leftStickButton;
                case "rightstick":
                case "r3":
                    return gamepad.rightStickButton;
                default:
                    return null;
            }
        }

        private static bool TryParseGamepadButton(string buttonName, out GamepadButton gamepadButton)
        {
            gamepadButton = GamepadButton.South;
            switch ((buttonName ?? string.Empty).ToLowerInvariant())
            {
                case "a":
                case "cross":
                    gamepadButton = GamepadButton.South;
                    return true;
                case "b":
                case "circle":
                    gamepadButton = GamepadButton.East;
                    return true;
                case "x":
                case "square":
                    gamepadButton = GamepadButton.West;
                    return true;
                case "y":
                case "triangle":
                    gamepadButton = GamepadButton.North;
                    return true;
                case "start":
                    gamepadButton = GamepadButton.Start;
                    return true;
                case "select":
                    gamepadButton = GamepadButton.Select;
                    return true;
                case "leftshoulder":
                case "l1":
                    gamepadButton = GamepadButton.LeftShoulder;
                    return true;
                case "rightshoulder":
                case "r1":
                    gamepadButton = GamepadButton.RightShoulder;
                    return true;
                case "leftstick":
                case "l3":
                    gamepadButton = GamepadButton.LeftStick;
                    return true;
                case "rightstick":
                case "r3":
                    gamepadButton = GamepadButton.RightStick;
                    return true;
                default:
                    return false;
            }
        }

        private static void ApplyGamepadButtonSnapshot(GamepadButton gamepadButton, bool pressed)
        {
            switch (gamepadButton)
            {
                case GamepadButton.South:
                    simulatedGamepadButtonA = pressed;
                    break;
                case GamepadButton.East:
                    simulatedGamepadButtonB = pressed;
                    break;
                case GamepadButton.West:
                    simulatedGamepadButtonX = pressed;
                    break;
                case GamepadButton.North:
                    simulatedGamepadButtonY = pressed;
                    break;
                case GamepadButton.Start:
                    simulatedGamepadStart = pressed;
                    break;
                case GamepadButton.Select:
                    simulatedGamepadSelect = pressed;
                    break;
                case GamepadButton.LeftShoulder:
                    simulatedGamepadLeftShoulder = pressed;
                    break;
                case GamepadButton.RightShoulder:
                    simulatedGamepadRightShoulder = pressed;
                    break;
                case GamepadButton.LeftStick:
                    simulatedGamepadLeftStickButton = pressed;
                    break;
                case GamepadButton.RightStick:
                    simulatedGamepadRightStickButton = pressed;
                    break;
            }
        }

        private static void ApplyMouseButtonSnapshot(MouseButton mouseButton, bool pressed)
        {
            switch (mouseButton)
            {
                case MouseButton.Left:
                    simulatedMouseLeftButton = pressed;
                    break;
                case MouseButton.Right:
                    simulatedMouseRightButton = pressed;
                    break;
                case MouseButton.Middle:
                    simulatedMouseMiddleButton = pressed;
                    break;
            }
        }

        private static void UpdateSimulatedTouch(int touchId, Vector2 position, UnityEngine.InputSystem.TouchPhase phase)
        {
            simulatedActiveTouches.RemoveAll(touch =>
            {
                var token = JToken.FromObject(touch);
                return token["id"]?.ToObject<int>() == touchId;
            });

            if (phase == UnityEngine.InputSystem.TouchPhase.Began)
            {
                simulatedTouchPressCount++;
            }
            else if (phase == UnityEngine.InputSystem.TouchPhase.Ended || phase == UnityEngine.InputSystem.TouchPhase.Canceled)
            {
                simulatedTouchReleaseCount++;
            }

            if (phase != UnityEngine.InputSystem.TouchPhase.None)
            {
                simulatedTouchLast = string.Format("{0}:{1}@{2:0.0},{3:0.0}", touchId, phase, position.x, position.y);
            }

            if (phase == UnityEngine.InputSystem.TouchPhase.None ||
                phase == UnityEngine.InputSystem.TouchPhase.Ended ||
                phase == UnityEngine.InputSystem.TouchPhase.Canceled)
            {
                return;
            }

            simulatedActiveTouches.Add(new
            {
                id = touchId,
                position = new { x = position.x, y = position.y },
                phase = phase.ToString()
            });

            simulatedTouchMaxSimultaneous = Mathf.Max(simulatedTouchMaxSimultaneous, simulatedActiveTouches.Count);
        }

        private static object GetKeyboardState()
        {
            var keyboards = InputSystem.devices
                .OfType<Keyboard>()
                .Where(device => device != null && device.added)
                .ToList();

            if (keyboards.Count == 0 && pressedKeys.Count == 0)
            {
                return null;
            }

            var currentlyPressed = keyboards
                .SelectMany(keyboard => keyboard.allKeys.Where(k => k != null && k.isPressed).Select(k => k.name))
                .Concat(pressedKeys.Select(key => key.ToString().ToLowerInvariant()))
                .Distinct(StringComparer.OrdinalIgnoreCase)
                .OrderBy(name => name, StringComparer.OrdinalIgnoreCase)
                .ToList();

            return new
            {
                connected = true,
                pressedKeys = currentlyPressed,
                deviceCount = keyboards.Count,
                lastTypedText = simulatedTypedText
            };
        }

        private static object GetMouseState()
        {
            var mice = GetTrackedAndKnownDevices<Mouse>("mouse");
            bool hasSnapshot =
                simulatedMousePosition != Vector2.zero ||
                simulatedMouseLeftButton ||
                simulatedMouseRightButton ||
                simulatedMouseMiddleButton ||
                simulatedMouseScroll != Vector2.zero;
            if (mice.Count == 0 && !hasSnapshot)
            {
                return null;
            }

            var mouse = mice.Count > 0
                ? GetTrackedDevice<Mouse>("mouse") ?? mice.OrderByDescending(GetMouseActivityScore).First()
                : null;
            
            return new
            {
                connected = true,
                deviceCount = mice.Count,
                position = new
                {
                    x = mouse != null && mouse.position.ReadValue() != Vector2.zero ? mouse.position.x.ReadValue() : simulatedMousePosition.x,
                    y = mouse != null && mouse.position.ReadValue() != Vector2.zero ? mouse.position.y.ReadValue() : simulatedMousePosition.y
                },
                leftButton = (mouse != null && mouse.leftButton.isPressed) || simulatedMouseLeftButton,
                rightButton = (mouse != null && mouse.rightButton.isPressed) || simulatedMouseRightButton,
                middleButton = (mouse != null && mouse.middleButton.isPressed) || simulatedMouseMiddleButton,
                scroll = new
                {
                    x = mouse != null && mouse.scroll.ReadValue() != Vector2.zero ? mouse.scroll.x.ReadValue() : simulatedMouseScroll.x,
                    y = mouse != null && mouse.scroll.ReadValue() != Vector2.zero ? mouse.scroll.y.ReadValue() : simulatedMouseScroll.y
                }
            };
        }

        private static object GetGamepadState()
        {
            var gamepads = GetTrackedAndKnownDevices<Gamepad>("gamepad");
            bool hasSnapshot =
                simulatedGamepadButtonA ||
                simulatedGamepadButtonB ||
                simulatedGamepadButtonX ||
                simulatedGamepadButtonY ||
                simulatedGamepadStart ||
                simulatedGamepadSelect ||
                simulatedGamepadLeftShoulder ||
                simulatedGamepadRightShoulder ||
                simulatedGamepadLeftStickButton ||
                simulatedGamepadRightStickButton ||
                simulatedGamepadLeftStick != Vector2.zero ||
                simulatedGamepadRightStick != Vector2.zero ||
                simulatedGamepadLeftTrigger > 0f ||
                simulatedGamepadRightTrigger > 0f ||
                simulatedGamepadDpad != Vector2.zero;
            if (gamepads.Count == 0 && !hasSnapshot)
            {
                return null;
            }

            var gamepad = gamepads.Count > 0
                ? GetTrackedDevice<Gamepad>("gamepad") ?? gamepads.OrderByDescending(GetGamepadActivityScore).First()
                : null;
            
            return new
            {
                connected = true,
                deviceCount = gamepads.Count,
                buttons = new
                {
                    a = (gamepad != null && gamepad.buttonSouth.isPressed) || simulatedGamepadButtonA,
                    b = (gamepad != null && gamepad.buttonEast.isPressed) || simulatedGamepadButtonB,
                    x = (gamepad != null && gamepad.buttonWest.isPressed) || simulatedGamepadButtonX,
                    y = (gamepad != null && gamepad.buttonNorth.isPressed) || simulatedGamepadButtonY,
                    start = (gamepad != null && gamepad.startButton.isPressed) || simulatedGamepadStart,
                    select = (gamepad != null && gamepad.selectButton.isPressed) || simulatedGamepadSelect,
                    leftShoulder = (gamepad != null && gamepad.leftShoulder.isPressed) || simulatedGamepadLeftShoulder,
                    rightShoulder = (gamepad != null && gamepad.rightShoulder.isPressed) || simulatedGamepadRightShoulder,
                    leftStick = (gamepad != null && gamepad.leftStickButton.isPressed) || simulatedGamepadLeftStickButton,
                    rightStick = (gamepad != null && gamepad.rightStickButton.isPressed) || simulatedGamepadRightStickButton
                },
                sticks = new
                {
                    left = new
                    {
                        x = gamepad != null && Mathf.Abs(gamepad.leftStick.x.ReadValue()) > Mathf.Epsilon ? gamepad.leftStick.x.ReadValue() : simulatedGamepadLeftStick.x,
                        y = gamepad != null && Mathf.Abs(gamepad.leftStick.y.ReadValue()) > Mathf.Epsilon ? gamepad.leftStick.y.ReadValue() : simulatedGamepadLeftStick.y
                    },
                    right = new
                    {
                        x = gamepad != null && Mathf.Abs(gamepad.rightStick.x.ReadValue()) > Mathf.Epsilon ? gamepad.rightStick.x.ReadValue() : simulatedGamepadRightStick.x,
                        y = gamepad != null && Mathf.Abs(gamepad.rightStick.y.ReadValue()) > Mathf.Epsilon ? gamepad.rightStick.y.ReadValue() : simulatedGamepadRightStick.y
                    }
                },
                triggers = new
                {
                    left = gamepad != null && gamepad.leftTrigger.ReadValue() > 0f ? gamepad.leftTrigger.ReadValue() : simulatedGamepadLeftTrigger,
                    right = gamepad != null && gamepad.rightTrigger.ReadValue() > 0f ? gamepad.rightTrigger.ReadValue() : simulatedGamepadRightTrigger
                },
                dpad = new
                {
                    x = gamepad != null && Mathf.Abs(gamepad.dpad.x.ReadValue()) > Mathf.Epsilon ? gamepad.dpad.x.ReadValue() : simulatedGamepadDpad.x,
                    y = gamepad != null && Mathf.Abs(gamepad.dpad.y.ReadValue()) > Mathf.Epsilon ? gamepad.dpad.y.ReadValue() : simulatedGamepadDpad.y
                }
            };
        }

        private static object GetTouchscreenState()
        {
            var touchscreens = GetTrackedAndKnownDevices<Touchscreen>("touchscreen");
            if (touchscreens.Count == 0 &&
                simulatedActiveTouches.Count == 0 &&
                simulatedTouchPressCount == 0 &&
                simulatedTouchReleaseCount == 0)
            {
                return null;
            }

            var touchscreen = touchscreens.Count > 0
                ? GetTrackedDevice<Touchscreen>("touchscreen") ?? touchscreens.OrderByDescending(GetTouchActivityScore).First()
                : null;
            
            var activeTouches = new List<object>();
            for (int i = 0; touchscreen != null && i < touchscreen.touches.Count; i++)
            {
                var touch = touchscreen.touches[i];
                // Check if touch is active based on phase (Began, Moved, or Stationary)
                var currentPhase = touch.phase.ReadValue();
                if (currentPhase != UnityEngine.InputSystem.TouchPhase.None && 
                    currentPhase != UnityEngine.InputSystem.TouchPhase.Ended &&
                    currentPhase != UnityEngine.InputSystem.TouchPhase.Canceled)
                {
                    var gesture = touchGestures.FirstOrDefault(g => g.Device == touchscreen &&
                        g.Started && !g.Released && g.Id + 1 == touch.touchId.ReadValue());
                    activeTouches.Add(new
                    {
                        id = gesture != null ? gesture.Id : i,
                        position = new { x = touch.position.x.ReadValue(), y = touch.position.y.ReadValue() },
                        phase = touch.phase.ReadValue().ToString()
                    });
                }
            }

            foreach (var touch in simulatedActiveTouches)
            {
                var token = JToken.FromObject(touch);
                var id = token["id"]?.ToObject<int?>();
                if (id == null)
                {
                    continue;
                }

                bool exists = activeTouches.Any(existing =>
                {
                    var existingToken = JToken.FromObject(existing);
                    return existingToken["id"]?.ToObject<int?>() == id;
                });

                if (!exists)
                {
                    activeTouches.Add(touch);
                }
            }
            
            return new
            {
                connected = true,
                deviceCount = touchscreens.Count,
                activeTouches = activeTouches,
                pressCount = simulatedTouchPressCount,
                releaseCount = simulatedTouchReleaseCount,
                maxSimultaneous = simulatedTouchMaxSimultaneous,
                lastTouch = simulatedTouchLast
            };
        }

        private static T GetTrackedDevice<T>(string deviceName) where T : InputDevice
        {
            if (!string.IsNullOrEmpty(deviceName) &&
                activeDevices.TryGetValue(deviceName, out var trackedDevice) &&
                trackedDevice is T typedTrackedDevice &&
                typedTrackedDevice.added)
            {
                return typedTrackedDevice;
            }

            return InputSystem.devices.OfType<T>().FirstOrDefault(device => device != null && device.added);
        }

        private static List<T> GetTrackedAndKnownDevices<T>(string deviceName) where T : InputDevice
        {
            var devices = new List<T>();
            var tracked = GetTrackedDevice<T>(deviceName);
            if (tracked != null)
            {
                devices.Add(tracked);
            }

            foreach (var device in InputSystem.devices.OfType<T>().Where(device => device != null && device.added))
            {
                if (!devices.Contains(device))
                {
                    devices.Add(device);
                }
            }

            return devices;
        }

        private static float GetMouseActivityScore(Mouse mouse)
        {
            if (mouse == null)
            {
                return float.MinValue;
            }

            var position = mouse.position.ReadValue();
            var scroll = mouse.scroll.ReadValue();
            float buttons =
                (mouse.leftButton.isPressed ? 1f : 0f) +
                (mouse.rightButton.isPressed ? 1f : 0f) +
                (mouse.middleButton.isPressed ? 1f : 0f);

            return position.sqrMagnitude + scroll.sqrMagnitude + (buttons * 1000f);
        }

        private static float GetGamepadActivityScore(Gamepad gamepad)
        {
            if (gamepad == null)
            {
                return float.MinValue;
            }

            float buttons =
                (gamepad.buttonSouth.isPressed ? 1f : 0f) +
                (gamepad.buttonEast.isPressed ? 1f : 0f) +
                (gamepad.buttonWest.isPressed ? 1f : 0f) +
                (gamepad.buttonNorth.isPressed ? 1f : 0f) +
                (gamepad.startButton.isPressed ? 1f : 0f) +
                (gamepad.selectButton.isPressed ? 1f : 0f);

            return
                gamepad.leftStick.ReadValue().sqrMagnitude +
                gamepad.rightStick.ReadValue().sqrMagnitude +
                gamepad.dpad.ReadValue().sqrMagnitude +
                gamepad.leftTrigger.ReadValue() +
                gamepad.rightTrigger.ReadValue() +
                (buttons * 1000f);
        }

        private static float GetTouchActivityScore(Touchscreen touchscreen)
        {
            if (touchscreen == null)
            {
                return float.MinValue;
            }

            float score = 0f;
            for (int i = 0; i < touchscreen.touches.Count; i++)
            {
                var touch = touchscreen.touches[i];
                var phase = touch.phase.ReadValue();
                if (phase == UnityEngine.InputSystem.TouchPhase.None)
                {
                    continue;
                }

                score += 1000f + touch.position.ReadValue().sqrMagnitude;
            }

            return score;
        }

        #endregion
    }
}
#endif
