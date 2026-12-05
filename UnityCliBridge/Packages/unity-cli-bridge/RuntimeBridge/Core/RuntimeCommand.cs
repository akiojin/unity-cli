using System;
using Newtonsoft.Json;
using Newtonsoft.Json.Linq;

namespace UnityCliBridge.RuntimeBridge
{
    /// <summary>
    /// Wire-compatible copy of the Editor bridge's Command model
    /// (Editor/Models/Command.cs). The Editor assembly cannot be referenced
    /// from a Player, so the runtime bridge carries its own model with the
    /// exact same JSON shape: {id, type, authToken, params}.
    /// </summary>
    [Serializable]
    internal sealed class RuntimeCommand
    {
        [JsonProperty("id")]
        public string Id { get; set; }

        [JsonProperty("type")]
        public string Type { get; set; }

        // Never include credentials in ToString or command diagnostics.
        [JsonProperty("authToken")]
        public string AuthToken { get; set; }

        [JsonProperty("params")]
        public JObject Parameters { get; set; }

        [JsonIgnore]
        public DateTime ReceivedAt { get; set; } = DateTime.Now;

        public override string ToString() => $"Command[{Id}]: {Type}";
    }
}
