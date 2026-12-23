using System;
using System.Collections.Generic;
using System.Linq;
using Newtonsoft.Json.Linq;
using UnityEngine;

namespace UnityCliBridge.RuntimeBridge
{
    /// <summary>Cooperating game adapter. The runner owns time, so do not advance the game elsewhere during a run.</summary>
    public interface IReplayScenario
    {
        /// <summary>Stable names, one per value written by ReadInput. At most 16.</summary>
        string[] InputNames { get; }
        // Claims by the game. They are recorded, not verified.
        bool SeedManaged { get; }
        bool WallClockIndependent { get; }
        void Restore(int seed);
        /// <summary>Read live devices. Not called while replaying.</summary>
        void ReadInput(float[] input);
        /// <summary>Advance exactly once by deltaTime using only these inputs.</summary>
        void Advance(float[] input, float deltaTime);
        void HashState(ref StateHash hash);
    }

    /// <summary>Own one run from a Player custom tool. Call Tick from the game's Update.</summary>
    public sealed class ReplayRun
    {
        private const int CatchUpLimit = 8;
        private readonly IReplayScenario world;
        private readonly ReplayRecording record, baseline;
        private readonly List<int> renderFrames = new List<int>();
        private readonly int limit;
        private readonly double stepMs;
        private readonly float[] input;
        private string outcome = "running", sequenceId;
        private JObject inputStatus;
        private int lastFrame = -1, armedFrame, pending, offset, maxCatchUp;
        private double? started;
        private double elapsed;
        private bool scaled;

        public bool Running { get; private set; } = true;
        public string Error { get; private set; }
        /// <summary>Completed fixed updates since Restore.</summary>
        public int Frame => record.Frames;

        private ReplayRun(IReplayScenario world, string mode, int seed, int frames, float stepSeconds, ReplayRecording baseline)
        {
            this.world = world ?? throw new ArgumentNullException(nameof(world));
            var names = (string[])world.InputNames?.Clone();
            ReplayRecording.CheckLimits(names, frames, stepSeconds);
            stepMs = stepSeconds * 1000d;
            var conditions = new JObject
            {
                ["fixedStepMs"] = stepMs, ["buildGuid"] = Application.buildGUID,
                ["platform"] = Application.platform.ToString(), ["unityVersion"] = Application.unityVersion,
                ["applicationVersion"] = Application.version,
                ["declaredByGame"] = new JObject
                {
                    ["seedManaged"] = world.SeedManaged, ["wallClockIndependent"] = world.WallClockIndependent
                }
            };
            if (baseline != null)
            {
                foreach (var key in new[] { "buildGuid", "platform" })
                    if ((string)baseline.Conditions[key] != (string)conditions[key])
                        throw new InvalidOperationException($"The recording has a different {key}. Record again with this build");
                if (!names.SequenceEqual(baseline.InputNames))
                    throw new InvalidOperationException("The recording has different input names");
            }
            this.baseline = baseline;
            limit = frames;
            input = new float[names.Length];
            record = new ReplayRecording(mode, seed, stepSeconds, names, conditions);
            world.Restore(seed);
            AddHash();
        }

        public static ReplayRun Record(IReplayScenario world, int seed, int frames, float stepSeconds = 1f / 60) =>
            new ReplayRun(world, "Replay", seed, frames, stepSeconds, null);

        public static ReplayRun Replay(IReplayScenario world, ReplayRecording recording)
        {
            if (recording == null) throw new ArgumentNullException(nameof(recording));
            return new ReplayRun(world, "Replay", recording.Seed, recording.Frames, recording.StepSeconds, recording);
        }

        /// <summary>Initialize and hold the game. It advances only through Step.</summary>
        public static ReplayRun StepMode(IReplayScenario world, int seed, int frames, float stepSeconds = 1f / 60) =>
            new ReplayRun(world, "Step", seed, frames, stepSeconds, null);

        /// <summary>Usable after the run ends, including a stopped run with at least one frame.</summary>
        public ReplayRecording Recording => Running || Frame == 0
            ? throw new InvalidOperationException("Finish a run with at least one frame first") : record;

        /// <summary>
        /// Advance the next frames, one per render frame. The optional sequence uses the
        /// create_input_sequence step format with frameOffset zero as the first of these frames.
        /// </summary>
        public JObject Step(int frames = 1, JArray sequence = null)
        {
            if (record.Mode != "Step" || !Running) throw new InvalidOperationException("Start a Step run first");
            if (pending > 0) throw new InvalidOperationException("The previous step request is still advancing");
            if (frames < 1 || frames > limit - Frame) throw new ArgumentException($"frames must be in [1, {limit - Frame}]");
            string id = null;
            if (sequence != null && sequence.Count > 0)
            {
                foreach (var item in sequence)
                {
                    var parameters = item["params"] as JObject;
                    if (item["frameOffset"]?.Type != JTokenType.Integer || (long)item["frameOffset"] >= frames)
                        throw new ArgumentException("Each input needs a frameOffset inside this step request");
                    if (parameters?["holdSeconds"] != null || (string)parameters?["action"] == "swipe")
                        throw new ArgumentException("Step cannot use wall-clock holds or swipes. Schedule press and release frames");
                }
                id = (string)FrameInput.Execute("create_input_sequence", new JObject
                {
                    ["clock"] = "render", ["mode"] = "Step", ["sequence"] = sequence
                })["sequenceId"];
            }
            sequenceId = id;
            inputStatus = null;
            armedFrame = Time.frameCount;
            offset = 0;
            pending = frames;
            return Results();
        }

        public void Tick() => Tick(Time.frameCount, FrameTrace.Now);

        internal void Tick(int renderFrame, double now)
        {
            if (!Running || renderFrame <= lastFrame) return;
            lastFrame = renderFrame;
            try
            {
                if (record.Mode == "Step") TickStep(renderFrame);
                else TickRealTime(renderFrame, now);
            }
            catch (Exception e)
            {
                Error = e.Message;
                Finish("error");
                throw;
            }
        }

        private void TickStep(int renderFrame)
        {
            // The request may arrive after this frame's input update. Start with the next frame.
            if (pending == 0 || renderFrame <= armedFrame) return;
            if (sequenceId != null && !FrameInput.Ready(sequenceId, offset)) return;
            offset++;
            pending--;
            Advance(renderFrame);
            if (pending == 0) inputStatus = InputStatus();
        }

        private void TickRealTime(int renderFrame, double now)
        {
            if (!started.HasValue) started = now;
            if (Time.timeScale != 1f) scaled = true;
            elapsed = now - started.Value;
            double due = Math.Min(limit, Math.Floor(elapsed / stepMs) + 1);
            int count = (int)Math.Min(CatchUpLimit, due - Frame);
            maxCatchUp = Math.Max(maxCatchUp, count);
            for (int i = 0; i < count && Running; i++) Advance(renderFrame);
        }

        private void Advance(int renderFrame)
        {
            int width = input.Length;
            if (baseline == null) world.ReadInput(input);
            else baseline.Inputs.CopyTo(Frame * width, input, 0, width);
            if (input.Any(v => float.IsNaN(v) || float.IsInfinity(v))) throw new ArgumentException("Non-finite input");
            // Keep a frame's input and hash paired if the adapter throws.
            var row = (float[])input.Clone();
            world.Advance(input, record.StepSeconds);
            record.Inputs.AddRange(row);
            AddHash();
            renderFrames.Add(renderFrame);
            if (Frame == limit) Finish("completed");
        }

        private void AddHash()
        {
            var hash = StateHash.Create();
            world.HashState(ref hash);
            record.Hashes.Add(hash.Value);
        }

        private void Finish(string value)
        {
            if (!Running) return;
            inputStatus = InputStatus();
            outcome = value;
            pending = 0;
            Running = false;
        }

        public void Stop() => Finish("stopped");

        private JObject InputStatus()
        {
            if (inputStatus != null || sequenceId == null) return inputStatus;
            return FrameInput.Execute("create_input_sequence", new JObject
            {
                ["operation"] = "status", ["sequenceId"] = sequenceId
            });
        }

        public JObject Results()
        {
            string invalid = record.Mode == "Step" ? "Step does not run at normal speed" :
                outcome != "completed" ? "The run did not complete" :
                scaled ? "timeScale was not 1" :
                maxCatchUp >= CatchUpLimit ? "The run fell behind real time" : null;
            return new JObject
            {
                ["mode"] = record.Mode,
                ["role"] = baseline != null ? "replay" : record.Mode == "Step" ? "step" : "record",
                ["equalSpeedEvidence"] = invalid == null, ["equalSpeedReason"] = invalid,
                ["running"] = Running, ["outcome"] = outcome, ["runError"] = Error,
                ["seed"] = record.Seed, ["frame"] = Frame, ["frameLimit"] = limit, ["pendingFrames"] = pending,
                ["stateHash"] = ReplayRecording.Hex(record.Hashes[Frame]),
                ["conditions"] = record.Conditions.DeepClone(),
                ["pace"] = record.Mode == "Step" ? null : new JObject
                {
                    ["elapsedMs"] = elapsed, ["simulatedMs"] = Math.Max(0, Frame - 1) * stepMs, ["maxCatchUp"] = maxCatchUp
                },
                ["comparison"] = baseline == null ? null : ReplayRecording.Compare(baseline, record, outcome == "completed"),
                ["stepInput"] = InputStatus()?.DeepClone()
            };
        }

        /// <summary>Page through logical frames with their render frame, input and resulting state hash.</summary>
        public JObject Frames(int offset = 0, int limit = 256)
        {
            if (offset < 0 || limit < 1 || limit > 1000) throw new ArgumentOutOfRangeException(nameof(limit), "Invalid page");
            var page = new JArray();
            int width = input.Length;
            for (int i = offset; i < Frame && page.Count < limit; i++)
            {
                var values = new JObject();
                for (int k = 0; k < width; k++) values[record.InputNames[k]] = record.Inputs[i * width + k];
                page.Add(new JObject
                {
                    ["frame"] = i + 1, ["renderFrame"] = renderFrames[i], ["input"] = values,
                    ["stateHash"] = ReplayRecording.Hex(record.Hashes[i + 1])
                });
            }
            return new JObject
            {
                ["mode"] = record.Mode, ["total"] = Frame, ["frames"] = page,
                ["nextOffset"] = Frame > offset + (long)page.Count ? offset + page.Count : (int?)null
            };
        }
    }
}
