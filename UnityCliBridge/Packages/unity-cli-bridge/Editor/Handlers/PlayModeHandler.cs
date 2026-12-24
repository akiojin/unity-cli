using System;
using System.Reflection;
using UnityEditor;
using UnityEngine;
using Newtonsoft.Json.Linq;
using UnityCliBridge.Logging;

namespace UnityCliBridge.Handlers
{
    /// <summary>
    /// Handles play mode control commands (play, pause, step, stop, get_state)
    /// </summary>
    public static class PlayModeHandler
    {
        private static DateTime _lastPlayRequestTime = DateTime.MinValue;
        private static bool _playRequested;
        private static double _scheduledTime;
        internal static event Action StateChanged;

        static PlayModeHandler()
        {
            EditorApplication.playModeStateChanged += _ => CancelPlayRequest();
        }

        private static void CancelPlayRequest()
        {
            EditorApplication.update -= DelayedEnter;
            _playRequested = false;
            _lastPlayRequestTime = DateTime.MinValue;
            StateChanged?.Invoke();
        }

        private static void DelayedEnter()
        {
            if (!_playRequested || EditorApplication.timeSinceStartup < _scheduledTime) return;
            CancelPlayRequest();
            if (!EditorApplication.isPlaying) EditorApplication.isPlaying = true;
        }

        public static JObject HandleCommand(string command, JObject parameters)
        {
            try
            {
                switch (command)
                {
                    case "play_game":
                        return HandlePlay(parameters);
                    case "pause_game":
                        return HandlePause();
                    case "step_game":
                        return HandleStep(parameters);
                    case "stop_game":
                        return HandleStop();
                    case "get_editor_state":
                        return HandleGetState();
                    default:
                        return CreateErrorResponse($"Unknown play mode command: {command}");
                }
            }
            catch (Exception e)
            {
                BridgeLogger.LogError("PlayModeHandler", $"Error handling command {command}: {e.Message}\n{e.StackTrace}");
                return CreateErrorResponse($"Error handling command: {e.Message}");
            }
        }

        private static JObject ReadCompilationState()
        {
            var options = new JObject { ["includeMessages"] = true, ["maxMessages"] = 100 };
            return JObject.FromObject(CompilationHandler.GetCompilationState(options));
        }

        private static JObject HandlePlay(JObject parameters)
        {
            try
            {
                // Pre-check: if compiling or there are compile errors, return immediately with reason
                var preComp = ReadCompilationState();
                bool preCompiling = EditorApplication.isCompiling;
                int preErrors = preComp?["errorCount"]?.ToObject<int?>() ?? 0;
                if (preCompiling || preErrors > 0)
                {
                    var diag = new JObject
                    {
                        ["reason"] = preCompiling ? "compiling" : "compile_errors",
                        ["compilation"] = preComp
                    };
                    return new JObject
                    {
                        ["status"] = "error",
                        ["error"] = preCompiling ? "Cannot enter play mode while compiling" : "Cannot enter play mode due to compile errors",
                        ["state"] = GetEditorState(),
                        ["diagnostics"] = diag
                    };
                }

                string message;
                if (!EditorApplication.isPlaying)
                {
                    CancelPlayRequest();
                    int delayMs = parameters["delayMs"]?.ToObject<int?>() ?? 300;
                    if (delayMs <= 0)
                    {
                        EditorApplication.isPlaying = true;
                        message = "Entered play mode";
                    }
                    else
                    {
                        _playRequested = true;
                        _lastPlayRequestTime = DateTime.UtcNow;
                        _scheduledTime = EditorApplication.timeSinceStartup + delayMs / 1000.0;
                        EditorApplication.update += DelayedEnter;
                        message = $"Play mode scheduled in {delayMs}ms";
                    }
                }
                else
                {
                    message = "Already in play mode";
                }

                return CreateSuccessResponse(message, GetEditorState());
            }
            catch (Exception e)
            {
                return CreateErrorResponse($"Error entering play mode: {e.Message}");
            }
        }

        private static JObject HandlePause()
        {
            try
            {
                if (EditorApplication.isPlaying)
                {
                    EditorApplication.isPaused = !EditorApplication.isPaused;
                    string message = EditorApplication.isPaused ? "Game paused" : "Game resumed";
                    return CreateSuccessResponse(message, GetEditorState());
                }
                
                return CreateErrorResponse("Cannot pause/resume: Not in play mode");
            }
            catch (Exception e)
            {
                return CreateErrorResponse($"Error pausing/resuming game: {e.Message}");
            }
        }

        // The Input System skips player updates whenever the Editor is paused, including during
        // EditorApplication.Step. This in-memory flag lets the stepped frame receive its input update.
        private static bool EnableInputWhilePaused(bool enabled)
        {
#if ENABLE_INPUT_SYSTEM
            const string flag = "RUN_PLAYER_UPDATES_IN_EDIT_MODE";
            var settings = UnityEngine.InputSystem.InputSystem.settings;
            if (enabled)
            {
                var read = settings.GetType().GetMethod("IsFeatureEnabled", BindingFlags.Instance | BindingFlags.NonPublic);
                if (read != null && (bool)read.Invoke(settings, new object[] { flag })) return false;
            }
            settings.SetInternalFeatureFlag(flag, enabled);
            return true;
#else
            return false;
#endif
        }

        private static JObject HandleStep(JObject parameters)
        {
            var token = parameters?["frames"];
            int count = 1;
            if (token != null && (token.Type != JTokenType.Integer || !int.TryParse(token.ToString(), out count) ||
                count < 1 || count > 1000))
                return CreateErrorResponse("frames must be an integer in [1, 1000]");
            if (!EditorApplication.isPlaying) return CreateErrorResponse("Cannot step: Not in play mode");
            if (!EditorApplication.isPaused) return CreateErrorResponse("Cannot step: Pause the game first with pause_game");

            int start = Time.frameCount;
            var frames = new JArray();
            string error = null;
            bool input = EnableInputWhilePaused(true);
            try
            {
                while (frames.Count < count && error == null)
                {
                    int before = Time.frameCount;
                    EditorApplication.Step();
                    if (Time.frameCount == before + 1) frames.Add(Time.frameCount);
                    else error = $"Expected frame {before + 1} but the Editor reports {Time.frameCount}";
                    if (error == null && frames.Count < count && (!EditorApplication.isPlaying || !EditorApplication.isPaused))
                        error = "The game left paused Play mode while stepping";
                }
            }
            finally
            {
                if (input) EnableInputWhilePaused(false);
            }
            var result = error == null
                ? CreateSuccessResponse($"Advanced {frames.Count} frame(s)", GetEditorState()) : CreateErrorResponse(error);
            result["mode"] = "Step";
            result["equalSpeedEvidence"] = false;
            result["startFrame"] = start;
            result["frames"] = frames;
            return result;
        }

        private static JObject HandleStop()
        {
            try
            {
                CancelPlayRequest();
                string message;
                if (EditorApplication.isPlaying)
                {
                    EditorApplication.isPlaying = false;
                    message = "Exited play mode";
                }
                else
                {
                    message = "Already stopped (not in play mode)";
                }

                return CreateSuccessResponse(message, GetEditorState());
            }
            catch (Exception e)
            {
                return CreateErrorResponse($"Error stopping play mode: {e.Message}");
            }
        }

        private static JObject HandleGetState()
        {
            try
            {
                var state = GetEditorState();
                return new JObject
                {
                    ["status"] = "success",
                    ["state"] = state
                };
            }
            catch (Exception e)
            {
                return CreateErrorResponse($"Error getting editor state: {e.Message}");
            }
        }

        private static JObject GetEditorState()
        {
            var state = new JObject
            {
                ["isPlaying"] = EditorApplication.isPlaying,
                ["isPaused"] = EditorApplication.isPaused,
                ["isCompiling"] = EditorApplication.isCompiling,
                ["isUpdating"] = EditorApplication.isUpdating,
                ["applicationPath"] = EditorApplication.applicationPath,
                ["applicationContentsPath"] = EditorApplication.applicationContentsPath,
                ["timeSinceStartup"] = EditorApplication.timeSinceStartup
            };
            // Diagnose playability
            try
            {
                var diag = new JObject();
                bool isCompiling = EditorApplication.isCompiling;
                bool isUpdating = EditorApplication.isUpdating;
                var compState = ReadCompilationState();
                int errorCount = compState?["errorCount"]?.ToObject<int?>() ?? 0;
                string reason = null;
                if (isCompiling) reason = "compiling";
                else if (errorCount > 0) reason = "compile_errors";
                else if (isUpdating) reason = "updating";
                else if (!EditorApplication.isPlaying && _playRequested)
                {
                    var sinceMs = (DateTime.UtcNow - _lastPlayRequestTime).TotalMilliseconds;
                    diag["msSincePlayRequested"] = sinceMs;
                    reason = "scheduled";
                }
                diag["reason"] = reason ?? (EditorApplication.isPlaying ? "in_play_mode" : "ready");
                diag["playRequested"] = _playRequested;
                diag["lastPlayRequestTime"] = _lastPlayRequestTime == DateTime.MinValue ? null : _lastPlayRequestTime.ToString("o");
                diag["compilation"] = compState;
                state["playability"] = diag;
            }
            catch { }
            return state;
        }

        private static JObject CreateSuccessResponse(string message, JObject state)
        {
            return new JObject
            {
                ["status"] = "success",
                ["message"] = message,
                ["state"] = state
            };
        }

        private static JObject CreateErrorResponse(string error)
        {
            return new JObject
            {
                ["status"] = "error",
                ["error"] = error
            };
        }
    }
}
