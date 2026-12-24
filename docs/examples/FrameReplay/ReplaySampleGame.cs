#if UNITY_CLI_RUNTIME && (UNITY_EDITOR || DEVELOPMENT_BUILD || UNITY_CLI_DEVELOPMENT_PLAYER)
using System;
using Newtonsoft.Json.Linq;
using UnityCliBridge.RuntimeBridge;
using UnityCliBridge.Tools;
using UnityEngine;
using UnityEngine.InputSystem;
using UnityEngine.Scripting;

/// <summary>Move with A/D and jump with J while seeded wind pushes the ship. Add to one GameObject.</summary>
public sealed class ReplaySampleGame : MonoBehaviour, IReplayScenario
{
    private System.Random random;
    private float position, height, velocity;
    private int updates, jumps, perturbFrame;
    private ReplayRun run;
    private ReplayRecording baseline;

    public string[] InputNames => new[] { "move", "jump" };
    public bool SeedManaged => true;
    public bool WallClockIndependent => true;

    public void Restore(int seed)
    {
        random = new System.Random(seed);
        position = height = velocity = 0;
        updates = jumps = 0;
        Draw();
    }

    public void ReadInput(float[] input)
    {
        var keyboard = Keyboard.current;
        if (keyboard == null) { input[0] = input[1] = 0; return; }
        input[0] = (keyboard.dKey.isPressed ? 1 : 0) - (keyboard.aKey.isPressed ? 1 : 0);
        input[1] = keyboard.jKey.isPressed ? 1 : 0;
    }

    public void Advance(float[] input, float deltaTime)
    {
        updates++;
        float wind = (float)random.NextDouble() - .5f;
        position += (input[0] * 5 + wind) * deltaTime;
        if (input[1] > 0 && height == 0) { velocity = 5; jumps++; }
        velocity -= 10 * deltaTime;
        height = Mathf.Max(0, height + velocity * deltaTime);
        if (height == 0) velocity = 0;
        if (updates == perturbFrame) position += .0001f; // Demonstrates divergence detection.
        Draw();
    }

    public void HashState(ref StateHash hash)
    {
        // Include every value that can affect a later update.
        hash.Add(updates);
        hash.Add(jumps);
        hash.Add(position);
        hash.Add(height);
        hash.Add(velocity);
    }

    private void Draw() => transform.position = new Vector3(position, height, 0);
    private void Update() => run?.Tick();

    private static ReplaySampleGame Game => FindFirstObjectByType<ReplaySampleGame>() ??
        throw new InvalidOperationException("Open the sample scene");
    private ReplayRun Run => run ?? throw new InvalidOperationException("Start a run first");

    private JObject Begin(Func<ReplayRun> create)
    {
        if (run != null && run.Running) throw new InvalidOperationException("Stop the current run first");
        run = create();
        return run.Results();
    }

    [Preserve, UnityCliTool("replay_record", Targets = ToolTargets.Player)]
    public static JObject Record(int seed = 42, int frames = 300)
    {
        var game = Game;
        game.perturbFrame = 0;
        return game.Begin(() => ReplayRun.Record(game, seed, frames));
    }

    /// <summary>Keep the finished run as the baseline and return it for storage.</summary>
    [Preserve, UnityCliTool("replay_export", Targets = ToolTargets.Player)]
    public static JObject Export()
    {
        var game = Game;
        game.baseline = game.Run.Recording;
        return game.baseline.ToJson();
    }

    [Preserve, UnityCliTool("replay_import", Targets = ToolTargets.Player)]
    public static JObject Import(string recording)
    {
        var game = Game;
        game.baseline = ReplayRecording.FromJson(JObject.Parse(recording));
        return new JObject { ["frames"] = game.baseline.Frames };
    }

    [Preserve, UnityCliTool("replay_play", Targets = ToolTargets.Player)]
    public static JObject Play(int perturbFrame = 0)
    {
        var game = Game;
        if (game.baseline == null) throw new InvalidOperationException("Export or import a recording first");
        return game.Begin(() =>
        {
            var next = ReplayRun.Replay(game, game.baseline);
            game.perturbFrame = perturbFrame;
            return next;
        });
    }

    [Preserve, UnityCliTool("replay_step_start", Targets = ToolTargets.Player)]
    public static JObject StepStart(int seed = 42, int frames = 300)
    {
        var game = Game;
        game.perturbFrame = 0;
        return game.Begin(() => ReplayRun.StepMode(game, seed, frames));
    }

    /// <param name="inputs">JSON array in the create_input_sequence step format.</param>
    [Preserve, UnityCliTool("replay_step", Targets = ToolTargets.Player)]
    public static JObject Step(int frames = 1, string inputs = null) =>
        Game.Run.Step(frames, inputs == null ? null : JArray.Parse(inputs));

    [Preserve, UnityCliTool("replay_stop", Targets = ToolTargets.Player)]
    public static JObject Stop()
    {
        Game.Run.Stop();
        return Game.Run.Results();
    }

    [Preserve, UnityCliTool("replay_results", Mutating = false, Targets = ToolTargets.Player)]
    public static JObject Results()
    {
        var game = Game;
        var result = game.Run.Results();
        result["state"] = new JObject { ["position"] = game.position, ["height"] = game.height, ["jumps"] = game.jumps };
        return result;
    }

    [Preserve, UnityCliTool("replay_frames", Mutating = false, Targets = ToolTargets.Player)]
    public static JObject Frames(int offset = 0, int limit = 256) => Game.Run.Frames(offset, limit);
}
#endif
