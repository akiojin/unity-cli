#if ENABLE_INPUT_SYSTEM && UNITY_CLI_RUNTIME && (UNITY_EDITOR || DEVELOPMENT_BUILD)
using System.Collections.Generic;
using UnityCliBridge.RuntimeBridge;
using UnityEngine;
using UnityEngine.InputSystem;
public sealed class InputProbe : MonoBehaviour
{
    readonly List<long> ids = new List<long>();
    double keys, mouse, pad, touch;
    [RuntimeInitializeOnLoadMethod(RuntimeInitializeLoadType.BeforeSceneLoad)]
    static void Create()
    {
        Screen.sleepTimeout = SleepTimeout.NeverSleep;
        Application.targetFrameRate = 60;
        UnityCliRuntime.Port = 6417;
        var probe = new GameObject("InputProbe");
        DontDestroyOnLoad(probe);
        probe.AddComponent<InputProbe>();
    }
    void Awake()
    {
        FrameTrace.ScheduledInputApplied += ids.Add;
        FrameTrace.Register("keys", () => keys);
        FrameTrace.Register("mouse", () => mouse);
        FrameTrace.Register("pad", () => pad);
        FrameTrace.Register("touch", () => touch);
    }
    void Update()
    {
        keys = (Keyboard.current?.jKey.isPressed == true ? 1 : 0) + (Keyboard.current?.kKey.isPressed == true ? 2 : 0);
        mouse = Mouse.current?.leftButton.isPressed == true ? 1 : 0;
        pad = Gamepad.current?.buttonSouth.isPressed == true ? 1 : 0;
        touch = Touchscreen.current?.primaryTouch.press.isPressed == true ? 1 : 0;
        foreach (var id in ids) FrameTrace.Consumed(id);
        ids.Clear();
    }
}
#endif
