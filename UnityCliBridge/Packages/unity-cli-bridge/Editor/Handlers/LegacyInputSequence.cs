#if UNITY_EDITOR && ENABLE_INPUT_SYSTEM
using System;
using System.Linq;
using System.Threading.Tasks;
using Newtonsoft.Json.Linq;
using UnityEditor;
using UnityEngine;
using UnityEngine.InputSystem;
using UnityEngine.InputSystem.LowLevel;

namespace UnityCliBridge.Handlers
{
    public static partial class InputSystemHandler
    {
        // Route through the normal Editor handlers to preserve every legacy action and response.
        public static Task<object> CreateInputSequence(JObject parameters)
        {
            if (parameters?["operation"] != null || parameters?["clock"] != null ||
                (parameters?["sequence"] as JArray)?.OfType<JObject>().Any(x => x["frameOffset"] != null) == true)
                return Task.FromResult<object>(FrameInput.Execute("create_input_sequence", parameters));

            if (!(parameters?["sequence"] is JArray steps) || steps.Count == 0)
                return Task.FromResult<object>(new { error = "sequence is required and must not be empty" });

            var delay = parameters.Value<int?>("delayBetween") ?? 100;
            var completion = new TaskCompletionSource<object>();
            var results = new JArray();
            var started = EditorApplication.timeSinceStartup;
            var due = started;
            var playing = Application.isPlaying;
            int lastFrame = -1;
            var sequenceId = Guid.NewGuid().ToString("N");
            bool running = false;
            int pendingStarts = 0;
            bool applied = false;

            void Finish(object response)
            {
                EditorApplication.update -= EditorTick;
                InputSystem.onBeforeUpdate -= PlayerTick;
                InputSystem.onAfterUpdate -= AfterInput;
                EditorApplication.playModeStateChanged -= Stop;
                AssemblyReloadEvents.beforeAssemblyReload -= Abort;
                completion.TrySetResult(response);
            }

            void Abort() => Finish(new { error = "Input sequence interrupted by Editor state change" });
            void Stop(PlayModeStateChange state) => Abort();

            void CompleteIfReady()
            {
                if (running || results.Count != steps.Count || pendingStarts != 0) return;
                Finish(new
                {
                    success = results.All(x => x.Value<bool>("success")),
                    results, totalSteps = steps.Count, delayBetween = delay,
                    totalDurationMs = (int)Math.Round((EditorApplication.timeSinceStartup - started) * 1000)
                });
            }

            void AfterInput()
            {
                if (!isForcingPlayerUpdate && InputState.currentUpdateType == InputUpdateType.Dynamic)
                    applied = results.Count == steps.Count && pendingStarts == 0;
            }

            void Advance()
            {
                if (running || pendingStarts != 0 || results.Count == steps.Count || EditorApplication.timeSinceStartup < due) return;
                running = true;
                try
                {
                    ProcessScheduledReleases();
                    var index = results.Count;
                    var step = steps[index] as JObject;
                    string type = step?["type"]?.ToString();
                    if (string.IsNullOrEmpty(type) || !(step["params"] is JObject args))
                        results.Add(new JObject { ["index"] = index, ["success"] = false, ["error"] = "Invalid sequence step format" });
                    else
                    {
                        traceSequence = sequenceId;
                        gestureQueued = () => { pendingStarts++; return () => pendingStarts--; };
                        object result;
                        switch (type.ToLowerInvariant())
                        {
                            case "keyboard": result = SimulateKeyboardInput(args); break;
                            case "mouse": result = SimulateMouseInput(args); break;
                            case "gamepad": result = SimulateGamepadInput(args); break;
                            case "touch": result = SimulateTouchInput(args); break;
                            default: result = new { error = $"Unknown input type: {type}" }; break;
                        }
                        var token = JObject.FromObject(result);
                        results.Add(new JObject
                        {
                            ["index"] = index, ["type"] = type, ["success"] = token["error"] == null && token.Value<bool?>("success") != false,
                            ["result"] = token
                        });
                    }
                    due = EditorApplication.timeSinceStartup + Math.Max(0, delay) / 1000d;
                }
                catch (Exception ex) { Finish(new { error = ex.Message }); }
                finally { gestureQueued = null; traceSequence = null; running = false; }
            }

            void PlayerTick()
            {
                if (isForcingPlayerUpdate || InputState.currentUpdateType != InputUpdateType.Dynamic ||
                    lastFrame == Time.frameCount) return;
                lastFrame = Time.frameCount;
                Advance();
            }

            void EditorTick()
            {
                if (playing && InputSystem.settings.updateMode == InputSettings.UpdateMode.ProcessEventsInDynamicUpdate)
                {
                    // Respond after the game has had its Update and the trace has sampled LateUpdate.
                    if (applied) CompleteIfReady();
                    return;
                }
                Advance();
                CompleteIfReady();
            }

            EditorApplication.update += EditorTick;
            if (playing)
            {
                InputSystem.onBeforeUpdate += PlayerTick;
                InputSystem.onAfterUpdate += AfterInput;
            }
            EditorApplication.playModeStateChanged += Stop;
            AssemblyReloadEvents.beforeAssemblyReload += Abort;
            return completion.Task;
        }
    }
}
#endif
