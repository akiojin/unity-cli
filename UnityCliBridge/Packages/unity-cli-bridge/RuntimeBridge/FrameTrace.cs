using System;
using System.Collections.Generic;
using Newtonsoft.Json.Linq;
using UnityEngine;

namespace UnityCliBridge.RuntimeBridge
{
    /// <summary>Main-thread hooks. Use a unique ID per state change, shared across stages.</summary>
    public static class FrameTrace
    {
        private static readonly Dictionary<string, Func<double>> Metrics = new Dictionary<string, Func<double>>();
        private static Func<double>[] readers;
        private static TraceBuffer buffer;
        public static bool Recording { get; private set; }
        internal static double Now => Time.realtimeSinceStartupAsDouble * 1000;

        [RuntimeInitializeOnLoadMethod(RuntimeInitializeLoadType.SubsystemRegistration)]
        internal static void Reset()
        {
            InputObservation.Inject = (id, sequence, reason, requested) =>
            {
                if (Recording) buffer.Mark(id, InputStage.Injected, Time.frameCount, Now, sequence, reason, requested);
            };
            ScheduledInputApplied = null;
            InputObservation.Apply = id =>
            {
                Applied(id);
                try { ScheduledInputApplied?.Invoke(id); }
                catch (Exception ex) { Debug.LogException(ex); }
            };
            Recording = false;
            buffer = null;
            readers = null;
            Metrics.Clear();
        }

        /// <summary>Register allocation-free readers before recording. Pass null to unregister.</summary>
        public static void Register(string name, Func<double> read)
        {
            if (string.IsNullOrWhiteSpace(name) || name.Length > 64) throw new ArgumentException(nameof(name));
            if (read == null) Metrics.Remove(name);
            else
            {
                if (Metrics.Count >= 16 && !Metrics.ContainsKey(name)) throw new InvalidOperationException("Maximum 16 trace metrics");
                Metrics[name] = read;
            }
        }

        public static void GameTick(long tick) { if (Recording) buffer.GameTick(tick); }
        public static void Injected(long id) => Mark(id, InputStage.Injected);
        public static void Applied(long id) => Mark(id, InputStage.Applied);
        public static long? CurrentInputId => InputObservation.Current;
        /// <summary>Retain the ID until game logic actually reads the corresponding state.</summary>
        public static event Action<long> ScheduledInputApplied;
        public static void Consumed(long id)
        {
            InputObservation.Consume?.Invoke(id, Time.frameCount);
            Mark(id, InputStage.Consumed);
        }
        public static void Reacted(long id) => Mark(id, InputStage.Reacted);
        private static void Mark(long id, InputStage stage)
        {
            if (Recording) buffer.Mark(id, stage, Time.frameCount, Now);
        }

        internal static void FixedTick() { if (Recording) buffer.FixedTick(); }
        internal static void Capture(double ms)
        {
            if (Recording) buffer.AddCapture(Time.frameCount, ms);
        }

        internal static void Sample(double bridgeMs)
        {
            if (!Recording) return;
            var start = Now;
            for (int i = 0; i < readers.Length; ++i)
            {
                try { buffer.Values[i] = readers[i](); }
                catch (Exception)
                {
                    buffer.Values[i] = double.NaN;
                    ++buffer.MetricErrors;
                }
            }
            buffer.Sample(Time.frameCount, start, Time.deltaTime, GC.CollectionCount(0), bridgeMs + (Now - start));
        }

        private static int Integer(JObject args, string key, int fallback, int min, int max)
        {
            if (args[key] == null) return fallback;
            if (args[key].Type != JTokenType.Integer || !int.TryParse(args[key].ToString(), out int value) ||
                value < min || value > max) throw new ArgumentException($"{key} must be an integer in [{min}, {max}]");
            return value;
        }

        internal static string Handle(RuntimeCommand command)
        {
            var args = command.Parameters ?? new JObject();
            var id = command.Id;
            string WrongState(string message) => RuntimeResponse.ErrorResult(id, message, "PRECONDITION_FAILED");
            try
            {
                switch (command.Type.ToLowerInvariant())
                {
                    case "start_frame_trace":
                    {
                        if (Recording) return WrongState("Stop the active trace first");
                        string mode = args["mode"]?.ToString();
                        if (mode != "Step" && mode != "Replay" && mode != "Realtime Agent" && mode != "Batch")
                            throw new ArgumentException("Specify mode: Step, Replay, Realtime Agent or Batch");
                        int capacity = Integer(args, "capacity", 36000, 1, 100000);
                        var token = args["budgetMs"];
                        if (token != null && token.Type != JTokenType.Integer && token.Type != JTokenType.Float)
                            throw new ArgumentException("budgetMs must be numeric");
                        double budget = token == null ? 1000d / 60 : (double)token;
                        if (!(budget > 0) || double.IsInfinity(budget)) throw new ArgumentException("Invalid budgetMs");
                        var names = new string[Metrics.Count];
                        readers = new Func<double>[names.Length];
                        int index = 0;
                        foreach (var metric in Metrics)
                        {
                            names[index] = metric.Key;
                            readers[index++] = metric.Value;
                        }
                        buffer = new TraceBuffer(capacity, budget, mode, names);
                        Recording = true;
                        return RuntimeResponse.SuccessResult(id, new { mode, capacity, budgetMs = budget, metrics = names });
                    }
                    case "stop_frame_trace":
                        if (!Recording) return WrongState("No active trace");
                        Recording = false;
                        readers = null;
                        return RuntimeResponse.SuccessResult(id, new { retained = buffer.Count });
                    default:
                        if (buffer == null || Recording) return WrongState("Stop a trace before reading");
                        int from = Integer(args, "fromFrame", 0, 0, int.MaxValue);
                        int to = Integer(args, "toFrame", int.MaxValue, from, int.MaxValue);
                        int offset = Integer(args, "offset", 0, 0, int.MaxValue);
                        int limit = Integer(args, "limit", 256, 1, 1000);
                        var result = buffer.Read(from, to, offset, limit);
                        result["device"] = SystemInfo.deviceModel;
                        result["platform"] = Application.platform.ToString();
                        result["build"] = Application.isEditor ? "Editor" : "Development";
                        result["buildGuid"] = Application.buildGUID;
                        result["active"] = false;
                        return RuntimeResponse.SuccessResult(id, result);
                }
            }
            catch (ArgumentException e)
            {
                return RuntimeResponse.ErrorResult(id, e.Message, "INVALID_ARGUMENT");
            }
        }
    }
}
