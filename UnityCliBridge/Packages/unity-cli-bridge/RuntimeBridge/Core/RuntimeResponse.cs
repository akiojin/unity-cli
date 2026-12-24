using System;
using System.Collections.Generic;
using Newtonsoft.Json;
using Newtonsoft.Json.Linq;
using UnityEngine;

namespace UnityCliBridge.RuntimeBridge
{
    /// <summary>
    /// Response envelope for the Player endpoint. Mirrors the Editor bridge's
    /// Response "new format" ({id, status, result|error, code}) so the CLI
    /// parses both endpoints the same way; the Editor-only editorState block
    /// is replaced by a playerState block (design §4.6: only additive,
    /// backwards-compatible fields).
    /// </summary>
    internal static class RuntimeResponse
    {
        internal static string BridgeVersion => RuntimeStamp.BridgeVersion ?? "unknown";

        private static Dictionary<string, object> PlayerState()
        {
            return new Dictionary<string, object>
            {
                ["endpointKind"] = "player",
                ["applicationVersion"] = Application.version,
                ["productName"] = Application.productName,
                ["unityVersion"] = Application.unityVersion,
                ["bridgeVersion"] = BridgeVersion,
                ["isDebugBuild"] = Debug.isDebugBuild,
                ["timestamp"] = DateTime.UtcNow.ToString("o")
            };
        }

        internal static string SuccessResult(string id, object result)
        {
            var response = new JObject
            {
                ["id"] = id,
                ["status"] = "success",
                ["success"] = true,
                ["version"] = BridgeVersion,
                ["result"] = result == null ? null : JToken.FromObject(result),
                ["playerState"] = JToken.FromObject(PlayerState())
            };
            return response.ToString(Formatting.None);
        }

        internal static string ErrorResult(string id, string errorMessage, string code = "UNKNOWN_ERROR", object details = null)
        {
            var response = new JObject
            {
                ["id"] = id,
                ["status"] = "error",
                ["success"] = false,
                ["version"] = BridgeVersion,
                ["error"] = errorMessage,
                ["code"] = code ?? "UNKNOWN_ERROR"
            };
            if (details != null)
            {
                response["details"] = JToken.FromObject(details);
            }
            return response.ToString(Formatting.None);
        }

        /// <summary>Response for the raw "ping" probe the host answers inline.</summary>
        internal static string Pong()
        {
            return SuccessResult(null, new
            {
                message = "pong",
                endpointKind = "player",
                applicationVersion = Application.version,
                timestamp = DateTime.UtcNow.ToString("o"),
                version = BridgeVersion
            });
        }
    }
}
