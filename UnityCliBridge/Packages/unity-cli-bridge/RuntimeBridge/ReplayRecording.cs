using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using Newtonsoft.Json.Linq;
using UnityEngine;

namespace UnityCliBridge.RuntimeBridge
{
    /// <summary>FNV-1a over exact bits. Only values added by the game can be compared.</summary>
    public struct StateHash
    {
        private ulong value;
        internal static StateHash Create() => new StateHash { value = 14695981039346656037UL };
        internal ulong Value => value;

        public void Add(long item)
        {
            unchecked
            {
                for (int shift = 0; shift < 64; shift += 8)
                    value = (value ^ (byte)(item >> shift)) * 1099511628211UL;
            }
        }

        public void Add(int item) => Add((long)item);
        public void Add(bool item) => Add(item ? 1L : 0L);
        public void Add(float item) => Add((long)BitConverter.SingleToInt32Bits(item));
        public void Add(double item) => Add(BitConverter.DoubleToInt64Bits(item));
        public void Add(Vector2 item) { Add(item.x); Add(item.y); }
        public void Add(Vector3 item) { Add(item.x); Add(item.y); Add(item.z); }
        public void Add(Quaternion item) { Add(item.x); Add(item.y); Add(item.z); Add(item.w); }
    }

    /// <summary>Inputs and state hashes of a finished run, portable between launches of one build.</summary>
    public sealed class ReplayRecording
    {
        internal const int MaxFrames = 36000, MaxInputs = 16;
        internal readonly string Mode;
        internal readonly int Seed;
        internal readonly float StepSeconds;
        internal readonly string[] InputNames;
        internal readonly JObject Conditions;
        // Inputs are flattened by frame. Hashes[0] is the initialized state, Hashes[n] follows update n.
        internal readonly List<float> Inputs = new List<float>();
        internal readonly List<ulong> Hashes = new List<ulong>();
        public int Frames => Hashes.Count - 1;

        internal ReplayRecording(string mode, int seed, float stepSeconds, string[] inputNames, JObject conditions)
        {
            Mode = mode;
            Seed = seed;
            StepSeconds = stepSeconds;
            InputNames = inputNames;
            Conditions = conditions;
        }

        internal static string Hex(ulong hash) => hash.ToString("x16", CultureInfo.InvariantCulture);

        public JObject ToJson()
        {
            var inputs = new JArray();
            for (int i = 0; i < Frames; i++) inputs.Add(new JArray(Inputs.Skip(i * InputNames.Length).Take(InputNames.Length)));
            return new JObject
            {
                ["version"] = 1, ["mode"] = Mode, ["seed"] = Seed, ["stepSeconds"] = StepSeconds,
                ["inputNames"] = new JArray(InputNames), ["conditions"] = Conditions.DeepClone(),
                ["inputs"] = inputs, ["hashes"] = new JArray(Hashes.Select(Hex))
            };
        }

        public static ReplayRecording FromJson(JObject json)
        {
            try
            {
                var names = json["inputNames"].Select(n => (string)n).ToArray();
                var mode = (string)json["mode"];
                if ((int)json["version"] != 1 || (mode != "Replay" && mode != "Step")) throw new FormatException("Unsupported version or mode");
                var result = new ReplayRecording(mode, (int)json["seed"], (float)json["stepSeconds"], names,
                    (JObject)json["conditions"].DeepClone());
                foreach (var row in (JArray)json["inputs"])
                {
                    if (((JArray)row).Count != names.Length) throw new FormatException("Input width mismatch");
                    foreach (var value in row) result.Inputs.Add((float)value);
                }
                foreach (var hash in (JArray)json["hashes"])
                    result.Hashes.Add(ulong.Parse((string)hash, NumberStyles.AllowHexSpecifier, CultureInfo.InvariantCulture));
                if (((JArray)json["inputs"]).Count != result.Frames) throw new FormatException("Input and hash counts differ");
                result.Validate();
                return result;
            }
            catch (Exception e) when (!(e is OutOfMemoryException))
            {
                throw new ArgumentException("Invalid recording: " + e.Message, e);
            }
        }

        private void Validate()
        {
            if (Frames < 1) throw new ArgumentException("A recording needs at least one frame");
            CheckLimits(InputNames, Frames, StepSeconds);
        }

        internal static void CheckLimits(string[] names, int frames, float stepSeconds)
        {
            if (names == null || names.Length > MaxInputs || names.Any(string.IsNullOrWhiteSpace) ||
                names.Distinct().Count() != names.Length)
                throw new ArgumentException("Specify at most 16 distinct input names");
            if (frames < 1 || frames > MaxFrames) throw new ArgumentException("frames must be in [1, 36000]");
            if (!(stepSeconds > 0 && stepSeconds <= 1)) throw new ArgumentException("The fixed step must be in (0, 1] seconds");
        }

        /// <summary>Compare two finished runs and report the first differing logical frame.</summary>
        public static JObject Compare(ReplayRecording expected, ReplayRecording actual) => Compare(expected, actual, true);

        internal static JObject Compare(ReplayRecording expected, ReplayRecording actual, bool finished)
        {
            int common = Math.Min(expected.Frames, actual.Frames), width = expected.InputNames.Length;
            if (!expected.InputNames.SequenceEqual(actual.InputNames)) throw new ArgumentException("Input names differ");
            JObject difference = null;
            int compared = common;
            for (int frame = 0; frame <= common && difference == null; frame++)
            {
                bool input = false;
                for (int i = 0; frame > 0 && i < width; i++)
                {
                    int at = (frame - 1) * width + i;
                    input |= BitConverter.SingleToInt32Bits(expected.Inputs[at]) != BitConverter.SingleToInt32Bits(actual.Inputs[at]);
                }
                if (!input && expected.Hashes[frame] == actual.Hashes[frame]) continue;
                compared = frame;
                difference = Difference(frame, input ? "input" : "state", expected, actual);
            }
            if (difference == null && finished && expected.Frames != actual.Frames)
                difference = Difference(common + 1, "length", expected, actual);
            return new JObject
            {
                ["verdict"] = difference != null ? "diverged" : finished ? "match" : "incomplete",
                ["baselineMode"] = expected.Mode, ["baselineFrames"] = expected.Frames,
                ["comparedFrames"] = compared, ["firstDivergence"] = difference
            };
        }

        private static JObject Difference(int frame, string kind, ReplayRecording expected, ReplayRecording actual) => new JObject
        {
            ["frame"] = frame, ["kind"] = kind,
            ["expectedHash"] = frame < expected.Hashes.Count ? Hex(expected.Hashes[frame]) : null,
            ["actualHash"] = frame < actual.Hashes.Count ? Hex(actual.Hashes[frame]) : null
        };
    }
}
