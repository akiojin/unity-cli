using System;
using System.Collections.Generic;
using System.Linq;
using Newtonsoft.Json.Linq;
using UnityEngine;

namespace UnityCliBridge.RuntimeBridge
{
    public enum AgentOutcome { Running, Success, Failure }

    /// <summary>Trusted game adapter. Observations must be snapshots, never live game objects or future events.</summary>
    public interface IAgentScenario<T>
    {
        void Restore(int seed);
        T ObservePlayer();
        T ObserveFull();
        // Consume normalized actions synchronously, then advance the game exactly once.
        AgentOutcome Advance(IReadOnlyList<Vector2> inputs);
    }

    public sealed class AgentSettings
    {
        public readonly string mode, scope;
        public readonly int observeEvery, inputEvery, precision, maxSimultaneous;
        public readonly float error;
        public readonly bool forbidFuture;

        public AgentSettings(string mode, string scope, int observeEvery = 1, int inputEvery = 1,
            int precision = 1000, float error = 0, int maxSimultaneous = 1, bool forbidFuture = true)
        {
            if (mode != "Realtime Agent" && mode != "Batch") throw new ArgumentException(nameof(mode));
            if (scope != "player" && scope != "full") throw new ArgumentException(nameof(scope));
            if (!forbidFuture) throw new ArgumentException("Future observations are prohibited");
            if (observeEvery < 1 || inputEvery < 1 || precision < 1 || precision > 1000000 ||
                !(error >= 0 && error <= 1) || maxSimultaneous < 1 || maxSimultaneous > 10)
                throw new ArgumentException("Invalid observation or input constraints");
            this.mode = mode;
            this.scope = scope;
            this.observeEvery = observeEvery;
            this.inputEvery = inputEvery;
            this.precision = precision;
            this.error = error;
            this.maxSimultaneous = maxSimultaneous;
            this.forbidFuture = forbidFuture;
        }
    }

    /// <summary>Own one run from a Player custom tool. Call Tick from the game's Update.</summary>
    public sealed class AgentRun<T>
    {
        private sealed class Trial
        {
            internal int Seed, Delay;
            internal TraceBuffer Buffer;
            internal string Outcome = "running";
        }

        private readonly IAgentScenario<T> world;
        private readonly Func<Func<T, Vector2[]>> createPolicy;
        private readonly AgentSettings settings;
        private readonly int[] delays;
        private readonly int repetitions, firstSeed, frames;
        private readonly List<Trial> trials = new List<Trial>();
        private readonly List<Vector2> inputs = new List<Vector2>(10);
        private readonly Queue<(int frame, Vector2[] actions)> pending = new Queue<(int, Vector2[])>();
        private readonly string[] columns;
        private readonly Dictionary<string, Func<double>> metrics;
        private Trial current;
        private System.Random random;
        private Func<T, Vector2[]> decide;
        private int lastInput, lastFrame = -1;
        public bool Running { get; private set; } = true;
        public string Error { get; private set; }

        public AgentRun(IAgentScenario<T> world, Func<Func<T, Vector2[]>> createPolicy,
            AgentSettings settings, int[] delays, int repetitions, int firstSeed, int frames,
            Dictionary<string, Func<double>> metrics = null)
        {
            this.world = world ?? throw new ArgumentNullException(nameof(world));
            this.createPolicy = createPolicy ?? throw new ArgumentNullException(nameof(createPolicy));
            this.settings = settings ?? throw new ArgumentNullException(nameof(settings));
            if (delays == null || delays.Length == 0 || delays.Length > 64 ||
                delays.Any(d => d < 0 || d >= frames) || delays.Distinct().Count() != delays.Length)
                throw new ArgumentException("Specify distinct delays from zero to frames - 1");
            if (repetitions < 1 || repetitions > 256 || frames < 1 || frames > 10000 ||
                delays.Length * repetitions > 256 || (long)delays.Length * repetitions * frames > 36000 ||
                firstSeed > int.MaxValue - (repetitions - 1))
                throw new ArgumentException("Maximum 256 trials, 10000 frames per trial and 36000 frames total");
            this.delays = (int[])delays.Clone();
            this.repetitions = repetitions;
            this.firstSeed = firstSeed;
            this.frames = frames;
            this.metrics = metrics == null ? new Dictionary<string, Func<double>>() :
                new Dictionary<string, Func<double>>(metrics);
            var names = new List<string> { "observed", "sourceFrame", "inputCount" };
            for (int i = 0; i < settings.maxSimultaneous; i++) { names.Add("x" + i); names.Add("y" + i); }
            if (this.metrics.Count > 16 || this.metrics.Any(m => m.Key.Length > 64 || names.Contains(m.Key) || m.Value == null))
                throw new ArgumentException("Invalid trace metric");
            columns = names.Concat(this.metrics.Keys).ToArray();
        }

        private void BeginTrial()
        {
            int seed = firstSeed + trials.Count % repetitions;
            current = new Trial
            {
                Seed = seed, Delay = delays[trials.Count / repetitions],
                Buffer = new TraceBuffer(frames, 1000d / 60, settings.mode, columns)
            };
            trials.Add(current);
            pending.Clear();
            lastInput = -1;
            random = new System.Random(seed);
            world.Restore(seed);
            decide = createPolicy();
        }

        private float Constrain(float value)
        {
            if (float.IsNaN(value) || float.IsInfinity(value)) throw new ArgumentException("Non-finite action");
            float noise = (float)(2 * random.NextDouble() - 1) * settings.error;
            return Mathf.Round(Mathf.Clamp01(value + noise) * settings.precision) / settings.precision;
        }

        public void Tick() => Tick(Time.frameCount);

        internal void Tick(int frame)
        {
            if (!Running || frame <= lastFrame) return;
            lastFrame = frame;
            try
            {
                if (settings.mode == "Realtime Agent" && Time.timeScale != 1f)
                    throw new InvalidOperationException("Realtime Agent requires timeScale 1");
                if (current == null) BeginTrial();
                Step(frame);
            }
            catch (Exception e)
            {
                Error = e.Message;
                Finish("error");
                throw;
            }
        }

        private void Step(int frame)
        {
            var trace = current.Buffer;
            var start = FrameTrace.Now;
            bool observed = trace.Count % settings.observeEvery == 0;
            if (observed)
            {
                var observation = settings.scope == "player" ? world.ObservePlayer() : world.ObserveFull();
                var actions = decide(observation);
                // Copy the proposal because a policy can reuse its output array.
                int count = Math.Min(actions.Length, settings.maxSimultaneous);
                var copy = new Vector2[count];
                Array.Copy(actions, copy, count);
                pending.Enqueue((frame, copy));
            }

            inputs.Clear();
            int source = -1;
            if (lastInput < 0 || frame - lastInput >= settings.inputEvery)
            {
                // Coalesce superseded decisions. Never apply a newer, ineligible observation.
                Vector2[] ready = null;
                while (pending.Count > 0 && frame - pending.Peek().frame >= current.Delay)
                    (source, ready) = pending.Dequeue();
                if (ready != null && ready.Length > 0)
                {
                    foreach (var action in ready) inputs.Add(new Vector2(Constrain(action.x), Constrain(action.y)));
                    lastInput = frame;
                }
            }
            double agentMs = FrameTrace.Now - start;
            var outcome = world.Advance(inputs);
            var after = FrameTrace.Now;
            var values = trace.Values;
            values[0] = observed ? 1 : 0;
            values[1] = inputs.Count == 0 ? double.NaN : source;
            values[2] = inputs.Count;
            int k = 3;
            for (int i = 0; i < settings.maxSimultaneous; i++)
            {
                values[k++] = i < inputs.Count ? inputs[i].x : double.NaN;
                values[k++] = i < inputs.Count ? inputs[i].y : double.NaN;
            }
            foreach (var metric in metrics) values[k++] = metric.Value();
            trace.Sample(frame, start, Time.deltaTime, GC.CollectionCount(0), agentMs + (FrameTrace.Now - after));
            if (outcome != AgentOutcome.Running || trace.Count == frames)
            {
                current.Outcome = outcome == AgentOutcome.Success ? "success" :
                    outcome == AgentOutcome.Failure ? "failure" : "timeout";
                current = null;
                if (trials.Count == repetitions * delays.Length) Finish(null);
            }
        }

        private void Finish(string outcome)
        {
            if (current != null) current.Outcome = outcome;
            current = null;
            pending.Clear();
            decide = null;
            Running = false;
        }

        public void Stop() => Finish("stopped");

        public JObject Results()
        {
            var rates = new JArray();
            foreach (int delay in delays)
            {
                var completed = trials.Where(t => t.Delay == delay &&
                    (t.Outcome == "success" || t.Outcome == "failure" || t.Outcome == "timeout")).ToList();
                int successes = completed.Count(t => t.Outcome == "success");
                rates.Add(new JObject
                {
                    ["scope"] = settings.scope, ["delayFrames"] = delay, ["completed"] = completed.Count,
                    ["successes"] = successes, ["successRate"] = completed.Count == 0 ? (double?)null : (double)successes / completed.Count
                });
            }
            return new JObject
            {
                ["mode"] = settings.mode, ["subject"] = "bot", ["constraints"] = JObject.FromObject(settings),
                ["running"] = Running, ["runError"] = Error, ["repetitions"] = repetitions,
                ["firstSeed"] = firstSeed, ["frameLimit"] = frames, ["rates"] = rates,
                ["trials"] = new JArray(trials.Select((t, i) => new JObject
                {
                    ["index"] = i, ["delayFrames"] = t.Delay, ["seed"] = t.Seed,
                    ["outcome"] = t.Outcome, ["frames"] = t.Buffer.Count
                }))
            };
        }

        public JObject Trace(int trial, int offset = 0, int limit = 256)
        {
            if (trial < 0 || trial >= trials.Count || offset < 0 || limit < 1 || limit > 1000)
                throw new ArgumentOutOfRangeException("Invalid trial or page");
            var t = trials[trial];
            if (t == current) throw new InvalidOperationException("Trial still running");
            var result = t.Buffer.Read(0, int.MaxValue, offset, limit);
            result["active"] = false;
            result["subject"] = "bot";
            result["constraints"] = JObject.FromObject(settings);
            result["index"] = trial;
            result["seed"] = t.Seed;
            result["delayFrames"] = t.Delay;
            result["outcome"] = t.Outcome;
            return result;
        }
    }
}
