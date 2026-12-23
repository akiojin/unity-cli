#if UNITY_CLI_RUNTIME && (UNITY_EDITOR || DEVELOPMENT_BUILD || UNITY_CLI_DEVELOPMENT_PLAYER)
using System;
using System.Collections.Generic;
using Newtonsoft.Json.Linq;
using UnityCliBridge.RuntimeBridge;
using UnityCliBridge.Tools;
using UnityEngine;
using UnityEngine.Scripting;

public partial class BulletHellGame
{
    private sealed class Snapshot
    {
        internal Vector2 Ship, Size;
        internal Vector2[] Bullets, Directions;
    }

    private sealed class Scenario : IAgentScenario<Snapshot>
    {
        private readonly BulletHellGame game;
        private readonly int limit;
        private int elapsed;
        private float clock;

        internal Scenario(BulletHellGame game, int limit)
        {
            this.game = game;
            this.limit = limit;
        }

        public void Restore(int seed)
        {
            elapsed = 0;
            clock = 0;
            game.StartGame();
            game.fireTimer = game.invTimer = 0;
            game.ChangeSpeed(2);
            game.ChangeDensity(2);
            var rng = new System.Random(seed);
            for (int i = 0; i < game.enemies.Count; i++)
            {
                game.enemyPhase[i] = (float)rng.NextDouble() * 2 * Mathf.PI;
                game.enemyFire[i] = .25f + (float)rng.NextDouble() * .5f;
            }
        }

        public Snapshot ObservePlayer() => new Snapshot
        {
            Ship = game.shipPos, Size = new Vector2(game.areaW, game.areaH),
            Bullets = game.eBulletPos.ToArray()
        };

        public Snapshot ObserveFull()
        {
            var state = ObservePlayer();
            state.Directions = game.eBulletDir.ToArray();
            return state;
        }

        public AgentOutcome Advance(IReadOnlyList<Vector2> inputs)
        {
            clock += Time.deltaTime;
            if (inputs.Count > 0)
                game.MoveShip(new Vector2(inputs[0].x * game.areaW, -inputs[0].y * game.areaH));
            game.GameStep(clock);
            if (game.hp < 3) return AgentOutcome.Failure;
            return ++elapsed == limit ? AgentOutcome.Success : AgentOutcome.Running;
        }
    }

    private static Vector2[] Dodge(Snapshot state)
    {
        // Choose the nearest safe lane on the same row using only visible positions.
        var best = state.Ship;
        float clearance = Clearance(state, best);
        if (clearance >= 150) return Array.Empty<Vector2>();
        for (int i = 1; i < 20; i++)
        {
            var lane = new Vector2(state.Size.x * i / 20, state.Ship.y);
            float score = Clearance(state, lane) - .05f * Mathf.Abs(lane.x - state.Ship.x);
            if (score <= clearance) continue;
            clearance = score;
            best = lane;
        }
        return new[] { new Vector2(best.x / state.Size.x, best.y / state.Size.y) };
    }

    private static float Clearance(Snapshot state, Vector2 position)
    {
        float distance = 300;
        foreach (var bullet in state.Bullets)
            distance = Mathf.Min(distance, Vector2.Distance(position, bullet));
        return distance;
    }

    private AgentRun<Snapshot> run;
    private static BulletHellGame Game => FindFirstObjectByType<BulletHellGame>() ??
        throw new InvalidOperationException("Open the BulletHell scene");
    private AgentRun<Snapshot> Run => run ?? throw new InvalidOperationException("Start an agent first");

    [Preserve, UnityCliTool("bullet_agent_start", Targets = ToolTargets.Player)]
    public static JObject StartAgent(string delays = "0,30", int repetitions = 2, int firstSeed = 42,
        int frames = 240, string scope = "player", string mode = "Batch", int observeEvery = 1,
        int inputEvery = 1, int precision = 1000, float error = 0, bool forbidFuture = true)
    {
        var game = Game;
        if (game.run != null && game.run.Running) throw new InvalidOperationException("Already running");
        var constraints = new AgentSettings(mode, scope, observeEvery, inputEvery, precision, error, 1, forbidFuture);
        game.run = new AgentRun<Snapshot>(new Scenario(game, frames), () => Dodge, constraints,
            Array.ConvertAll(delays.Split(','), int.Parse), repetitions, firstSeed, frames,
            new Dictionary<string, Func<double>>
            {
                ["hp"] = () => game.hp, ["bullets"] = () => game.eBulletPos.Count,
                ["shipX"] = () => game.shipPos.x, ["shipY"] = () => game.shipPos.y
            });
        return game.run.Results();
    }

    [Preserve, UnityCliTool("bullet_agent_stop", Targets = ToolTargets.Player)]
    public static JObject StopAgent()
    {
        var game = Game;
        if (game.Run.Running)
        {
            game.Run.Stop();
            game.EndGame();
        }
        return game.Run.Results();
    }

    [Preserve, UnityCliTool("bullet_agent_results", Mutating = false, Targets = ToolTargets.Player)]
    public static JObject Results() => Game.Run.Results();

    [Preserve, UnityCliTool("bullet_agent_trace", Mutating = false, Targets = ToolTargets.Player)]
    public static JObject Trace(int trial, int offset = 0, int limit = 256) => Game.Run.Trace(trial, offset, limit);
}
#endif
