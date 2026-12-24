#pragma warning disable UAC0009 // Unity 6 still supplies the per-build symbol.
#if !UNITY_7000_0_OR_NEWER && DEVELOPMENT_BUILD
#define UNITY_CLI_DEVELOPMENT_PLAYER
#endif
#pragma warning restore UAC0009
#if ENABLE_INPUT_SYSTEM && UNITY_INPUT_SYSTEM_PACKAGE && (UNITY_EDITOR || (UNITY_CLI_DEVELOPMENT_PLAYER && UNITY_CLI_RUNTIME))
using System;
using Newtonsoft.Json.Linq;
using UnityEngine;
using UnityEngine.InputSystem;
using UnityEngine.InputSystem.LowLevel;
using Phase = UnityEngine.InputSystem.TouchPhase;

namespace UnityCliBridge
{
    // Only devices added here are ever written or removed. Read the current virtual state
    // before every change so another reservation's simultaneous controls survive a release.
    internal static class VirtualInput
    {
        private static Keyboard keyboard;
        private static Gamepad pad;
        private static Mouse mouse;
        private static Touchscreen screen;

        internal static void Prepare(string device)
        {
            switch (device)
            {
                case "keyboard":
                    if (keyboard == null || !keyboard.added) keyboard = InputSystem.AddDevice<Keyboard>("UnityCliFrameKeyboard");
                    break;
                case "gamepad":
                    if (pad == null || !pad.added) pad = InputSystem.AddDevice<Gamepad>("UnityCliFrameGamepad");
                    break;
                case "mouse":
                    if (mouse == null || !mouse.added) mouse = InputSystem.AddDevice<Mouse>("UnityCliFrameMouse");
                    break;
                case "touch":
                    if (screen == null || !screen.added) screen = InputSystem.AddDevice<Touchscreen>("UnityCliFrameTouch");
                    break;
            }
        }

        internal static void Reset()
        {
            foreach (var device in new InputDevice[] { keyboard, pad, mouse, screen })
                if (device != null && device.added) InputSystem.RemoveDevice(device);
            keyboard = null;
            pad = null;
            mouse = null;
            screen = null;
        }

        private static T Button<T>(string value) where T : struct
        {
            if (string.IsNullOrWhiteSpace(value) || !char.IsLetter(value[0]) ||
                !Enum.TryParse(value, true, out T result) || !Enum.IsDefined(typeof(T), result))
                throw new ArgumentException($"Unknown {typeof(T).Name}: {value}");
            return result;
        }

        private static float Number(JObject args, string name, float fallback = 0)
        {
            if (args[name] == null) return fallback;
            if (args[name].Type != JTokenType.Integer && args[name].Type != JTokenType.Float)
                throw new ArgumentException($"{name} must be a number");
            var value = (float)args[name];
            if (float.IsNaN(value) || float.IsInfinity(value)) throw new ArgumentException($"{name} must be finite");
            return value;
        }

        private static float RawAxis(float value)
        {
            if (value == 0) return 0;
            var settings = InputSystem.settings;
            return Mathf.Sign(value) * Mathf.Lerp(settings.defaultDeadzoneMin, settings.defaultDeadzoneMax, Mathf.Abs(value));
        }

        internal static FrameInput.Step Parse(string type, JObject args, int offset)
        {
            string action = args.Value<string>("action");
            float hold = Number(args, "holdSeconds");
            if (hold < 0) throw new ArgumentException("holdSeconds must be nonnegative");
            var step = new FrameInput.Step { Device = type, Offset = offset };
            if (hold > 0) step.Duration = hold;
            string direction = args.Value<string>("buttonAction") ?? "press";
            if (direction != "press" && direction != "release") throw new ArgumentException("Invalid buttonAction");
            switch (type)
            {
                case "keyboard" when action == "press" || action == "release":
                {
                    var key = Button<Key>(args.Value<string>("key"));
                    if (key == Key.None || key.ToString() == "IMESelected") throw new ArgumentException("Invalid key");
                    step.Control = "keyboard/" + key;
                    void Set(bool pressed)
                    {
                        keyboard.CopyState<KeyboardState>(out var state);
                        if (pressed) state.Press(key); else state.Release(key);
                        keyboard.MakeCurrent();
                        InputState.Change(keyboard, state, InputUpdateType.Dynamic);
                    }
                    step.Press = () => Set(action == "press");
                    if (action == "press") step.Release = () => Set(false);
                    break;
                }
                case "mouse" when action == "move" || action == "scroll":
                {
                    var pos = action == "move" ? new Vector2(Number(args, "x"), Number(args, "y"))
                        : new Vector2(Number(args, "deltaX"), Number(args, "deltaY"));
                    bool absolute = args.Value<bool?>("absolute") ?? true;
                    step.Control = "mouse/" + action;
                    step.Press = () =>
                    {
                        mouse.CopyState<MouseState>(out var state);
                        if (action == "scroll") state.scroll = pos;
                        else
                        {
                            state.delta = absolute ? pos - state.position : pos;
                            state.position += state.delta;
                        }
                        mouse.MakeCurrent();
                        InputState.Change(mouse, state, InputUpdateType.Dynamic);
                    };
                    break;
                }
                case "mouse" when action == "button" || action == "click":
                {
                    var button = Button<MouseButton>(args.Value<string>("button") ?? "left");
                    step.Control = "mouse/" + button;
                    void Set(bool pressed)
                    {
                        mouse.CopyState<MouseState>(out var state);
                        mouse.MakeCurrent();
                        InputState.Change(mouse, state.WithButton(button, pressed), InputUpdateType.Dynamic);
                    }
                    step.Press = () => Set(direction == "press");
                    if (direction == "press") step.Release = () => Set(false);
                    if (action == "click") step.Duration = hold;
                    break;
                }
                case "gamepad" when action == "button":
                {
                    var button = Button<GamepadButton>(args.Value<string>("button"));
                    if ((int)button >= 16) throw new ArgumentException("Use trigger for analog triggers");
                    step.Control = "gamepad/" + button;
                    void Set(bool pressed)
                    {
                        pad.CopyState<GamepadState>(out var state);
                        pad.MakeCurrent();
                        InputState.Change(pad, state.WithButton(button, pressed), InputUpdateType.Dynamic);
                    }
                    step.Press = () => Set(direction == "press");
                    if (direction == "press") step.Release = () => Set(false);
                    break;
                }
                case "gamepad" when action == "stick" || action == "trigger":
                {
                    string side = args.Value<string>(action) ?? "left";
                    if (side != "left" && side != "right") throw new ArgumentException("Invalid side");
                    step.Control = "gamepad/" + side + "/" + action;
                    var desired = new Vector2(Number(args, "x"), Number(args, "y"));
                    var value = Mathf.Clamp01(Number(args, "value"));
                    void Set(bool active)
                    {
                        pad.CopyState<GamepadState>(out var state);
                        if (action == "stick")
                        {
                            var raw = active ? new Vector2(RawAxis(desired.x), RawAxis(desired.y)) : Vector2.zero;
                            if (side == "left") state.leftStick = raw; else state.rightStick = raw;
                        }
                        else if (side == "left") state.leftTrigger = active ? value : 0;
                        else state.rightTrigger = active ? value : 0;
                        pad.MakeCurrent();
                        InputState.Change(pad, state, InputUpdateType.Dynamic);
                    }
                    step.Press = () => Set(true);
                    if (action == "stick" ? desired != Vector2.zero : value > 0) step.Release = () => Set(false);
                    break;
                }
                case "touch" when action == "tap" || action == "swipe":
                {
                    if (!int.TryParse(args["touchId"]?.ToString() ?? "0", out int index) || index < 0 || index >= 10)
                        throw new ArgumentException("touchId must be in [0,9]");
                    step.Control = "touch/" + index;
                    var start = action == "swipe" ? new Vector2(Number(args, "startX"), Number(args, "startY"))
                        : new Vector2(Number(args, "x"), Number(args, "y"));
                    var end = new Vector2(Number(args, "endX"), Number(args, "endY"));
                    var position = start;
                    void Send(Phase next, Vector2 point)
                    {
                        screen.MakeCurrent();
                        var contact = screen.touches[index];
                        var state = contact.ReadValue();
                        if (next == Phase.Began)
                        {
                            state = new TouchState
                            {
                                touchId = index + 1, startPosition = point, startTime = InputState.currentTime,
                                isPrimaryTouch = !screen.primaryTouch.press.isPressed ||
                                    screen.primaryTouch.touchId.ReadValue() == index + 1
                            };
                        }
                        state.delta = point - position;
                        state.position = position = point;
                        state.phase = next;
                        // Use the same state controls that Touchscreen updates for native contacts.
                        // A queued event may be deferred to a later update by the runtime.
                        if (state.isPrimaryTouch) InputState.Change(screen.primaryTouch, ref state, InputUpdateType.Dynamic);
                        InputState.Change(contact, ref state, InputUpdateType.Dynamic);
                        if (contact.phase.ReadValue() != next) throw new InvalidOperationException("Touch state was not applied");
                    }
                    step.Press = () => Send(Phase.Began, start);
                    step.Release = () => Send(Phase.Ended, position);
                    step.Duration = action == "swipe" ? Number(args, "duration", 500) / 1000d : hold;
                    if (step.Duration < 0) throw new ArgumentException("Negative swipe duration");
                    if (action == "swipe") step.Move = t => Send(Phase.Moved, Vector2.Lerp(start, end, t));
                    break;
                }
                default: throw new ArgumentException($"Unsupported frame input: {type}/{action}");
            }
            return step;
        }
    }
}
#endif
