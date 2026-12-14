using System;
using System.IO;
using UnityEngine;
using UnityEngine.InputSystem;
using UnityEngine.InputSystem.LowLevel;
#if UNITY_CLI_RUNTIME
using UnityCliBridge.RuntimeBridge;
#endif

public class TraceProbe : MonoBehaviour
{
    static string condition;
    int count, gc, events, samples;
    double previous, queued;
    bool down, pending;
    Keyboard keyboard;
    double[] times = new double[600], latency = new double[60];

    [RuntimeInitializeOnLoadMethod(RuntimeInitializeLoadType.BeforeSceneLoad)]
    static void Setup()
    {
        Application.targetFrameRate = 60;
        QualitySettings.vSyncCount = 0;
        Screen.sleepTimeout = SleepTimeout.NeverSleep;
        condition = "nonbundled";
#if UNITY_CLI_RUNTIME
        condition = "long";
#if UNITY_ANDROID && !UNITY_EDITOR
        using (var unity = new AndroidJavaClass("com.unity3d.player.UnityPlayer"))
        using (var activity = unity.GetStatic<AndroidJavaObject>("currentActivity"))
        using (var intent = activity.Call<AndroidJavaObject>("getIntent"))
            condition = intent.Call<string>("getStringExtra", "condition") ?? "idle";
#endif
        UnityCliRuntime.DisableStartup = condition == "disabled";
#endif
        var go = new GameObject("TraceProbe");
        DontDestroyOnLoad(go);
        go.AddComponent<TraceProbe>();
    }
    void Start()
    {
#if UNITY_CLI_RUNTIME
        FrameTrace.Register("probe", () => count);
        InputSystem.onAfterUpdate += AfterInput;
#endif
        if (condition == "input" || condition == "trace" || condition == "capture" || condition == "long")
            keyboard = InputSystem.AddDevice<Keyboard>();
    }
#if UNITY_CLI_RUNTIME
    void AfterInput()
    {
        if (pending && keyboard.jKey.isPressed == down && InputState.currentUpdateType == InputUpdateType.Dynamic)
            FrameTrace.Applied(events);
    }
    void OnDestroy() => InputSystem.onAfterUpdate -= AfterInput;
#endif
    void Update()
    {
        count++;
        if (count < 120) return;
        var now = Time.realtimeSinceStartupAsDouble;
        var n = count - 120;
        if (n == 0) gc = GC.CollectionCount(0);
        else if (n <= 600) times[n-1] = (now-previous)*1000;
        previous = now;
        if (pending && keyboard.jKey.isPressed == down)
        {
            pending = false;
            if (samples < latency.Length) latency[samples++] = (now-queued)*1000;
#if UNITY_CLI_RUNTIME
            FrameTrace.Consumed(events);
            FrameTrace.Reacted(events);
#endif
        }
        if (keyboard != null && n % 10 == 0 && n < 600)
        {
            queued = Time.realtimeSinceStartupAsDouble;
            down = !down;
            events++;
#if UNITY_CLI_RUNTIME
            FrameTrace.Injected(events);
#endif
            InputSystem.QueueStateEvent(keyboard, down ? new KeyboardState(Key.J) : new KeyboardState());
            pending = true;
        }
        if (n == 600)
        {
            var collections = GC.CollectionCount(0)-gc;
            File.WriteAllText(Path.Combine(Application.persistentDataPath,condition+".json"),
                JsonUtility.ToJson(new Report { name=condition, intervals=times, delays=latency, inputs=samples, gc=collections }));
            Debug.Log("TRACE680 completed "+condition);
        }
    }
    [Serializable] public class Report { public string name; public double[] intervals, delays; public int inputs,gc; }
}
