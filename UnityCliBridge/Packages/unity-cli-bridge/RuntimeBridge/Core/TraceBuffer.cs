using System;
using System.Collections.Generic;
using Newtonsoft.Json.Linq;

namespace UnityCliBridge.RuntimeBridge
{
    internal enum InputStage { Injected, Applied, Consumed, Reacted }

    // Main-thread writer. Only Read, after recording stops, builds a JSON tree.
    internal sealed class TraceBuffer
    {
        private struct SampleRow
        {
            internal int Frame, Gc;
            internal long? Fixed, Game;
            internal double Ms, DeltaTime, Bridge;
            internal double? Duration;
        }

        private struct Marker
        {
            internal long Id;
            internal InputStage Stage;
            internal string Sequence, Reason;
            internal int? Requested;
            internal int Frame;
            internal double Ms;
            internal long? Fixed, Game;

            internal JObject Json() => new JObject
            {
                ["frame"] = Frame, ["ms"] = Ms, ["fixedTick"] = Fixed, ["gameTick"] = Game
            };
        }

        private readonly SampleRow[] rows;
        private readonly Marker[] markers;
        private readonly double[] numbers;
        private readonly string[] names;
        private readonly double budget;
        private readonly string mode;
        private int head, count, markerHead, markerCount, previousGc;
        private long overwritten, missing, dropped, fixedTick;
        private long? gameTick;
        internal readonly double[] Values;
        internal bool Captured;
        internal int MetricErrors;
        internal int Count => count;

        internal TraceBuffer(int capacity, double budget, string mode, string[] names)
        {
            rows = new SampleRow[capacity];
            markers = new Marker[Math.Max(64, capacity * 4)];
            this.budget = budget;
            this.mode = mode;
            this.names = names;
            numbers = new double[capacity * names.Length];
            Values = new double[names.Length];
        }

        internal void FixedTick() => ++fixedTick;
        internal void GameTick(long tick) => gameTick = tick;
        private long? Physics => fixedTick == 0 ? (long?)null : fixedTick;
        private int Last => (head + rows.Length - 1) % rows.Length;

        internal void Mark(long id, InputStage stage, int frame, double ms,
            string sequence = null, string reason = null, int? requested = null)
        {
            if (markerCount == markers.Length) ++dropped;
            else ++markerCount;
            markers[markerHead] = new Marker
            {
                Id = id, Stage = stage, Frame = frame, Ms = ms, Fixed = Physics, Game = gameTick,
                Sequence = sequence, Reason = reason, Requested = requested
            };
            markerHead = (markerHead + 1) % markers.Length;
        }

        internal void AddCapture(int frame, double ms)
        {
            Captured = true;
            if (count > 0 && rows[Last].Frame == frame) rows[Last].Bridge += ms;
        }

        internal void Sample(int frame, double ms, float deltaTime, int gc, double bridge)
        {
            var row = new SampleRow
            {
                Frame = frame, Ms = ms, Fixed = Physics, Game = gameTick,
                DeltaTime = deltaTime, Bridge = bridge
            };
            if (count > 0)
            {
                var previous = rows[Last];
                long distance = (long)frame - previous.Frame;
                if (distance == 1) row.Duration = ms - previous.Ms;
                else missing += Math.Max(0, distance - 1);
                row.Gc = Math.Max(0, gc - previousGc);
            }
            previousGc = gc;
            rows[head] = row;
            Array.Copy(Values, 0, numbers, head * names.Length, names.Length);
            head = (head + 1) % rows.Length;
            if (count == rows.Length) ++overwritten;
            else ++count;
        }

        private JObject Row(int slot)
        {
            var row = rows[slot];
            var values = new JObject();
            for (int i = 0; i < names.Length; ++i)
            {
                var value = numbers[slot * names.Length + i];
                values[names[i]] = double.IsNaN(value) || double.IsInfinity(value) ? JValue.CreateNull() : new JValue(value);
            }
            return new JObject
            {
                ["frame"] = row.Frame, ["ms"] = row.Ms, ["fixedTick"] = row.Fixed,
                ["gameTick"] = row.Game, ["deltaTime"] = row.DeltaTime, ["frameMs"] = row.Duration,
                ["bridgeMs"] = row.Bridge, ["gc"] = row.Gc, ["values"] = values
            };
        }

        private static JObject Difference(Marker? a, Marker? b)
        {
            if (!a.HasValue || !b.HasValue) return null;
            return new JObject
            {
                ["frames"] = b.Value.Frame - a.Value.Frame, ["ms"] = b.Value.Ms - a.Value.Ms
            };
        }

        // Return all known stages for each input touching this page, even across page boundaries.
        private JArray Inputs(int first, int last)
        {
            var matches = new Dictionary<long, Marker?[]>();
            for (int pass = 0; pass < 2; ++pass)
            {
                for (int i = 0; i < markerCount; ++i)
                {
                    var mark = markers[(markerHead + markers.Length - markerCount + i) % markers.Length];
                    if (pass == 0)
                    {
                        if (mark.Frame >= first && mark.Frame <= last && !matches.ContainsKey(mark.Id))
                            matches.Add(mark.Id, new Marker?[4]);
                    }
                    else if (matches.TryGetValue(mark.Id, out var stages))
                        stages[(int)mark.Stage] = mark;
                }
            }
            var result = new JArray();
            foreach (var pair in matches)
            {
                var stages = pair.Value;
                result.Add(new JObject
                {
                    ["sequenceId"] = stages[0]?.Sequence, ["reason"] = stages[0]?.Reason,
                    ["requestedFrame"] = stages[0]?.Requested,
                    ["id"] = pair.Key, ["injected"] = stages[0]?.Json(), ["applied"] = stages[1]?.Json(),
                    ["consumed"] = stages[2]?.Json(), ["reacted"] = stages[3]?.Json(),
                    ["injectionToApplication"] = Difference(stages[0], stages[1]),
                    ["applicationToConsumption"] = Difference(stages[1], stages[2]),
                    ["consumptionToReaction"] = Difference(stages[2], stages[3]),
                    ["injectionToReaction"] = Difference(stages[0], stages[3])
                });
            }
            return result;
        }

        internal JObject Read(int from, int to, int offset, int limit)
        {
            var frames = new JArray();
            var durations = new List<double>(count);
            int total = 0, gc = 0, hitches = 0, run = 0, longest = 0;
            for (int i = 0; i < count; ++i)
            {
                int slot = (head + rows.Length - count + i) % rows.Length;
                var row = rows[slot];
                if (row.Frame < from || row.Frame > to) continue;
                if (total++ >= offset && frames.Count < limit) frames.Add(Row(slot));
                gc += row.Gc;
                if (row.Duration.HasValue) durations.Add(row.Duration.Value);
                if (row.Duration > budget)
                {
                    ++hitches;
                    longest = Math.Max(longest, ++run);
                }
                else run = 0;
            }
            durations.Sort();
            int n = durations.Count;
            double? Percentile(int p) => n == 0 ? (double?)null : durations[(n * p - 1) / 100];
            return new JObject
            {
                ["mode"] = mode, ["recording"] = true, ["capture"] = Captured,
                ["budgetMs"] = budget, ["overwritten"] = overwritten, ["missing"] = missing,
                ["droppedInputMarkers"] = dropped, ["metricErrors"] = MetricErrors,
                ["total"] = total, ["frames"] = frames,
                ["nextOffset"] = total > offset + (long)frames.Count ? offset + frames.Count : (int?)null,
                ["inputs"] = frames.Count == 0 ? new JArray() :
                    Inputs((int)frames.First["frame"], (int)frames.Last["frame"]),
                ["stats"] = new JObject
                {
                    ["count"] = n, ["p50"] = Percentile(50), ["p95"] = Percentile(95),
                    ["p99"] = Percentile(99), ["max"] = Percentile(100), ["gc"] = gc,
                    ["hitches"] = hitches, ["longestRun"] = longest,
                    ["overBudgetRate"] = n == 0 ? (double?)null : (double)hitches / n
                }
            };
        }
    }
}
