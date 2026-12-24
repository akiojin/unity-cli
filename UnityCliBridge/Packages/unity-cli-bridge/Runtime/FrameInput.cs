#pragma warning disable UAC0009 // Unity 6 still supplies the per-build symbol.
#if !UNITY_7000_0_OR_NEWER && DEVELOPMENT_BUILD
#define UNITY_CLI_DEVELOPMENT_PLAYER
#endif
#pragma warning restore UAC0009
#if UNITY_EDITOR || (UNITY_CLI_DEVELOPMENT_PLAYER && UNITY_CLI_RUNTIME)
using System;
using System.Collections.Generic;
using System.Linq;
using Newtonsoft.Json.Linq;
using UnityEngine;
#if ENABLE_INPUT_SYSTEM && UNITY_INPUT_SYSTEM_PACKAGE
using UnityEngine.InputSystem;
using UnityEngine.InputSystem.LowLevel;
#endif

namespace UnityCliBridge
{
    internal static class FrameInput
    {
        internal static JObject Execute(string tool, JObject args)
        {
#if ENABLE_INPUT_SYSTEM && UNITY_INPUT_SYSTEM_PACKAGE
            args = args ?? new JObject();
            if (!Application.isPlaying || InputSystem.settings.updateMode != InputSettings.UpdateMode.ProcessEventsInDynamicUpdate ||
                (args["clock"] != null && (string)args["clock"] != "render"))
                throw new InvalidOperationException("Frame input requires Play Mode or a Player with Dynamic updates and clock=render");

            if (tool != "create_input_sequence")
            {
                var single = new JObject { ["type"] = tool.Substring("input_".Length), ["params"] = args, ["frameOffset"] = 0 };
                args = new JObject { ["sequence"] = new JArray(single), ["mode"] = args["mode"] };
            }
            var operation = args.Value<string>("operation") ?? "schedule";
            if (operation == "status" || operation == "cancel")
            {
                if (args["sequence"] != null || args["delayBetween"] != null)
                    throw new ArgumentException("Do not include steps in a status or cancel request");
                var job = Jobs.Find(x => x.Id == args.Value<string>("sequenceId"));
                if (job == null) throw new ArgumentException("Unknown sequenceId");
                if (operation == "cancel") job.Cancelled = true;
                return job.Describe();
            }
            if (operation != "schedule" || args["sequenceId"] != null || !(args["sequence"] is JArray steps) || steps.Count < 1 || steps.Count > 1024 ||
                args["delayBetween"] != null)
                throw new ArgumentException("Specify 1–1024 frame steps without delayBetween");
            var mode = args.Value<string>("mode") ?? "Replay";
            if (mode != "Replay" && mode != "Step" && mode != "Batch" && mode != "Realtime Agent")
                throw new ArgumentException("Unknown verification mode");
            var sequence = new Job(mode);
            int previous = 0;
            foreach (var item in steps)
            {
                if (!(item is JObject step) || !(step["params"] is JObject parameters) ||
                    step["clock"] != null || step["tick"] != null || step["frameOffset"]?.Type != JTokenType.Integer ||
                    !int.TryParse(step["frameOffset"].ToString(), out int offset) || offset < previous ||
                    offset > int.MaxValue - Time.frameCount - 1)
                    throw new ArgumentException("Each step needs params and a nonnegative, nondecreasing frameOffset");
                sequence.Steps.Add(VirtualInput.Parse(step.Value<string>("type"), parameters, offset));
                previous = offset;
            }
            if (Jobs.Count >= 128)
            {
                var oldest = Jobs.Find(x => x.Finished && !Held.Values.Any(h => h.Job == x));
                if (oldest == null) throw new InvalidOperationException("Too many active input sequences");
                foreach (var change in oldest.Changes) ById.Remove(change.Id);
                Jobs.Remove(oldest);
            }
            foreach (var step in sequence.Steps) VirtualInput.Prepare(step.Device);
            Jobs.Add(sequence);
            Subscribe();
            return new JObject { ["sequenceId"] = sequence.Id, ["mode"] = mode, ["status"] = "accepted" };
#else
            throw new InvalidOperationException("Input System is unavailable. Legacy Input Manager cannot receive injected input.");
#endif
        }

        /// <summary>
        /// Whether a stepped game may run the frame at this offset. False until every input due by then
        /// is applied. Throws when the sequence ended early or already passed the frame.
        /// </summary>
        internal static bool Ready(string id, int offset)
        {
#if ENABLE_INPUT_SYSTEM && UNITY_INPUT_SYSTEM_PACKAGE
            var job = Jobs.Find(x => x.Id == id);
            if (job == null || job.Cancelled || job.Failed)
                throw new InvalidOperationException("The reserved input was cancelled or could not be applied");
            if (job.Next > 0 && job.Steps[job.Next - 1].Offset > offset)
                throw new InvalidOperationException("The game skipped a frame that had reserved input");
            return job.Origin.HasValue && (job.Next == job.Steps.Count || job.Steps[job.Next].Offset > offset);
#else
            return true;
#endif
        }

#if ENABLE_INPUT_SYSTEM && UNITY_INPUT_SYSTEM_PACKAGE
        internal sealed class Step
        {
            internal int Offset;
            internal string Device, Control;
            internal Action Press, Release;
            internal Action<float> Move;
            internal double? Duration;
        }

        private sealed class Change
        {
            internal readonly long Id = InputObservation.NewId();
            internal string Reason, Control, Error;
            internal int Index, Requested;
            internal int? Applied, Consumed;

            internal JObject Describe() => new JObject
            {
                ["inputId"] = Id, ["index"] = Index, ["reason"] = Reason, ["control"] = Control,
                ["requestedFrame"] = Requested, ["appliedFrame"] = Applied, ["consumedFrame"] = Consumed,
                ["late"] = Applied > Requested, ["error"] = Error
            };
        }

        private sealed class Job
        {
            internal readonly string Id = Guid.NewGuid().ToString("N");
            internal readonly List<Step> Steps = new List<Step>();
            internal readonly List<Change> Changes = new List<Change>();
            internal int DroppedMovements;
            internal readonly string Mode;
            internal int? Origin;
            internal int Next;
            internal bool Cancelled, Failed;
            internal bool Finished => Cancelled || Failed || Next == Steps.Count;
            internal Job(string mode) { Mode = mode; }

            internal JObject Describe() => new JObject
            {
                ["sequenceId"] = Id, ["mode"] = Mode, ["baseFrame"] = Origin,
                ["status"] = Failed ? "failed" : Cancelled ? "cancelled" : Finished ? "completed" : Origin.HasValue ? "running" : "accepted",
                ["totalSteps"] = Steps.Count, ["unexecuted"] = Steps.Count - Next,
                ["droppedMovements"] = DroppedMovements,
                ["held"] = new JArray(Held.Where(x => x.Value.Job == this).Select(x => x.Key)),
                ["changes"] = new JArray(Changes.Select(x => x.Describe()))
            };
        }

        private sealed class Hold
        {
            internal Job Job;
            internal Step Step;
            internal int Index;
            internal double Since;
            internal bool AtEnd;
        }

        private static readonly List<Job> Jobs = new List<Job>();
        private static readonly Dictionary<string, Hold> Held = new Dictionary<string, Hold>();
        private static readonly Dictionary<long, Change> ById = new Dictionary<long, Change>();
        private static readonly List<Hold> Updating = new List<Hold>();
        private static int lastFrame = -1;
        private static bool subscribed;

        private static void Subscribe()
        {
            if (subscribed) return;
            subscribed = true;
            InputSystem.onBeforeUpdate += Before;
            InputObservation.Consume = (id, frame) =>
            {
                if (ById.TryGetValue(id, out var change) && !change.Consumed.HasValue) change.Consumed = frame;
            };
#if UNITY_EDITOR
            UnityEditor.EditorApplication.playModeStateChanged += OnMode;
#endif
        }

#if UNITY_EDITOR
        private static void OnMode(UnityEditor.PlayModeStateChange state)
        {
            if (state == UnityEditor.PlayModeStateChange.ExitingPlayMode) Reset();
        }
#endif

        [RuntimeInitializeOnLoadMethod(RuntimeInitializeLoadType.SubsystemRegistration)]
        internal static void Reset()
        {
            if (!subscribed) return;
            InputSystem.onBeforeUpdate -= Before;
#if UNITY_EDITOR
            UnityEditor.EditorApplication.playModeStateChanged -= OnMode;
#endif
            InputObservation.Consume = null;
            Jobs.Clear();
            Held.Clear();
            ById.Clear();
            Updating.Clear();
            VirtualInput.Reset();
            lastFrame = -1;
            subscribed = false;
        }

        private static void Before()
        {
            if (InputState.currentUpdateType != InputUpdateType.Dynamic || !Application.isPlaying ||
                InputSystem.settings.updateMode != InputSettings.UpdateMode.ProcessEventsInDynamicUpdate) return;
            Advance(Time.frameCount, Time.realtimeSinceStartupAsDouble);
        }

        internal static void Advance(int frame, double now)
        {
            if (lastFrame == frame) return;
            lastFrame = frame;
            Updating.Clear();
            foreach (var hold in Held.Values) Updating.Add(hold);
            foreach (var hold in Updating)
            {
                var job = hold.Job;
                var step = hold.Step;
                bool cancel = job.Cancelled || job.Failed;
                if (!cancel && !step.Duration.HasValue) continue;
                var elapsed = now - hold.Since;
                if (!cancel && step.Move != null && !hold.AtEnd)
                {
                    var progress = step.Duration <= 0 ? 1 : Mathf.Clamp01((float)(elapsed / step.Duration.Value));
                    Run(job, hold.Index, "gesture", frame, frame, () => step.Move(progress));
                    hold.AtEnd = progress >= 1;
                    continue;
                }
                if (!cancel && elapsed < step.Duration.Value) continue;
                Run(job, hold.Index, cancel ? "cancelRelease" : "automaticRelease", frame, frame, step.Release);
                Held.Remove(step.Control);
            }

            foreach (var job in Jobs)
            {
                if (job.Finished) continue;
                if (!job.Origin.HasValue) job.Origin = frame;
                // Preserve separate offset groups even if a Dynamic update was missed.
                int requested = job.Origin.Value + job.Steps[job.Next].Offset;
                if (requested > frame) continue;
                while (!job.Finished && job.Origin.Value + job.Steps[job.Next].Offset == requested)
                {
                    int index = job.Next++;
                    var step = job.Steps[index];
                    if (!Run(job, index, "step", requested, frame, step.Press)) break;
                    if (step.Release == null) Held.Remove(step.Control);
                    else Held[step.Control] = new Hold { Job = job, Step = step, Index = index, Since = now };
                }
            }
        }

        private static bool Run(Job job, int index, string reason, int requested, int frame, Action apply)
        {
            var step = job.Steps[index];
            var change = new Change { Index = index, Control = step.Control, Reason = reason, Requested = requested };
            // Long swipes can outlive the status history. Keep steps and releases queryable
            // and continue emitting every movement to the independent trace ring.
            if (reason == "gesture" && job.Changes.Count >= 4096) job.DroppedMovements++;
            else
            {
                job.Changes.Add(change);
                ById.Add(change.Id, change);
            }
            InputObservation.Begin(change.Id, job.Id, reason, requested);
            try
            {
                apply();
                change.Applied = frame;
                return true;
            }
            catch (Exception ex)
            {
                job.Failed = true;
                change.Error = ex.Message;
                return false;
            }
            finally { InputObservation.End(change.Id, change.Applied.HasValue); }
        }

#endif
    }
}
#endif
