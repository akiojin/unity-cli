using System;
using System.Collections.Generic;
using Newtonsoft.Json.Linq;
using UnityEngine;

namespace UnityCliBridge.RuntimeBridge
{
    /// <summary>
    /// Player command router: the design §4.5 minimum set only. Everything is
    /// synchronous on the main thread (the host's Update pump calls this).
    /// take_screenshot is intercepted by the host before routing because it
    /// needs an end-of-frame coroutine; quit_player is answered here with a
    /// success result and the host starts the actual quit only after that
    /// response has been flushed.
    /// </summary>
    internal static class RuntimeCommandRouter
    {
        internal static string Handle(RuntimeCommand command, RuntimeToolRegistry registry)
        {
            var type = command?.Type ?? string.Empty;
            switch (type.ToLowerInvariant())
            {
                case "input_keyboard":
                case "input_mouse":
                case "input_touch":
                case "input_gamepad":
                case "create_input_sequence":
                    try
                    {
                        return RuntimeResponse.SuccessResult(command.Id, FrameInput.Execute(type.ToLowerInvariant(), command.Parameters));
                    }
                    catch (InvalidOperationException ex)
                    {
                        return RuntimeResponse.ErrorResult(command.Id, ex.Message, "INPUT_UNAVAILABLE");
                    }
                    catch (Exception ex) when (ex is ArgumentException || ex is FormatException || ex is InvalidCastException)
                    {
                        return RuntimeResponse.ErrorResult(command.Id, ex.Message, "INVALID_ARGUMENT");
                    }
                case "start_frame_trace":
                case "stop_frame_trace":
                case "get_frame_trace":
                    return FrameTrace.Handle(command);
                case "ping":
                    return RuntimeResponse.SuccessResult(command.Id, new
                    {
                        message = "pong",
                        echo = command.Parameters?["message"]?.ToString(),
                        timestamp = DateTime.UtcNow.ToString("o"),
                        bridgeVersion = RuntimeResponse.BridgeVersion,
                        endpointKind = "player",
                        applicationVersion = Application.version,
                        productName = Application.productName,
                        projectPath = RuntimeStamp.ProjectPath
                    });
                case "list_tools":
                {
                    var tools = RuntimeToolRegistry.DescribeBuiltins();
                    foreach (var custom in registry.DescribeCustom()) tools.Add(custom);
                    var result = new JObject { ["tools"] = tools };
                    if (registry.Warnings.Count > 0)
                    {
                        result["warnings"] = new JArray(registry.Warnings);
                    }
                    return RuntimeResponse.SuccessResult(command.Id, result);
                }
                case "get_logs":
                    return RuntimeResponse.SuccessResult(command.Id, GetLogs(command.Parameters));
                case "clear_logs":
                    RuntimeLogCapture.ClearLogs();
                    return RuntimeResponse.SuccessResult(command.Id, new
                    {
                        message = "Logs cleared successfully",
                        timestamp = DateTime.UtcNow.ToString("o")
                    });
                case "get_hierarchy":
                    return RuntimeResponse.SuccessResult(command.Id, RuntimeSceneHandlers.GetHierarchy(command.Parameters));
                case "find_gameobject":
                    return RuntimeResponse.SuccessResult(command.Id, RuntimeSceneHandlers.FindGameObjects(command.Parameters));
                case "get_gameobject_details":
                    return RuntimeResponse.SuccessResult(command.Id, RuntimeSceneHandlers.GetGameObjectDetails(command.Parameters));
                case "get_component_values":
                    return RuntimeResponse.SuccessResult(command.Id, RuntimeSceneHandlers.GetComponentValues(command.Parameters));
                case "eval_csharp":
                    // Design §4.5: no dynamic code execution in a shipped Player.
                    return RuntimeResponse.ErrorResult(command.Id,
                        "eval_csharp is not supported in a built Player", "EVAL_NOT_SUPPORTED_IN_PLAYER",
                        new { commandType = command.Type });
                case "quit_player":
                    // Success here is the acknowledgement: the host quits the
                    // Player only after this response has been flushed.
                    return RuntimeResponse.SuccessResult(command.Id, new
                    {
                        message = "Player is quitting",
                        timestamp = DateTime.UtcNow.ToString("o")
                    });
                case "take_screenshot":
                    return RuntimeResponse.ErrorResult(command.Id,
                        $"Command '{type}' must be handled by the runtime bridge host", "INTERNAL_ERROR",
                        new { commandType = command.Type });
                default:
                    if (registry.TryHandle(command, out var customResponse))
                    {
                        return customResponse;
                    }
                    return RuntimeResponse.ErrorResult(command?.Id,
                        $"Unknown command type: {command?.Type}", "UNKNOWN_COMMAND",
                        new { commandType = command?.Type });
            }
        }

        private static object GetLogs(JObject parameters)
        {
            var count = parameters?["count"]?.ToObject<int>() ?? 100;
            if (count < 1) count = 1;
            if (count > 1000) count = 1000;
            var includeStackTrace = parameters?["includeStackTrace"]?.ToObject<bool>() ?? false;

            LogType? filter = null;
            var typeName = parameters?["type"]?.ToString();
            if (!string.IsNullOrEmpty(typeName) && Enum.TryParse<LogType>(typeName, true, out var parsed))
            {
                filter = parsed;
            }

            var entries = new List<object>();
            foreach (var entry in RuntimeLogCapture.GetLogs(count, filter))
            {
                var item = new Dictionary<string, object>
                {
                    ["message"] = entry.message,
                    ["logType"] = entry.logType.ToString(),
                    ["timestamp"] = entry.timestamp.ToString("o")
                };
                if (includeStackTrace)
                {
                    item["stackTrace"] = entry.stackTrace;
                }
                entries.Add(item);
            }
            return new { count = entries.Count, logs = entries };
        }
    }
}
