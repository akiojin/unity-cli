using System;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using Newtonsoft.Json;
using Newtonsoft.Json.Linq;
using UnityEngine;

namespace UnityCliBridge.RuntimeBridge
{
    /// <summary>
    /// Per-Player discovery lockfile (<c>~/.unity-cli/players/&lt;pid&gt;.json</c>),
    /// the Player counterpart of the Editor lockfile (design §4.1). The schema
    /// is the Editor schema plus <c>kind:"player"</c>, <c>applicationVersion</c>
    /// and <c>productName</c>; the Rust side (src/core/player_discovery.rs)
    /// requires pid/projectPath/host/port/heartbeatAt and kind == "player".
    /// A background timer refreshes the heartbeat so the file stays fresh
    /// while the main thread is busy, exactly like the Editor version.
    /// </summary>
    internal static class PlayerLockfile
    {
        internal const int SchemaVersion = 1;
        internal const int HeartbeatIntervalMs = 5000;
        internal const string DirectoryEnvVar = "UNITY_CLI_PLAYERS_DIR";

        private static readonly object gate = new object();
        private static Timer heartbeatTimer;
        private static JObject current;

        internal static string DirectoryPath => ResolveDirectory(
            Environment.GetEnvironmentVariable(DirectoryEnvVar),
            Environment.GetFolderPath(Environment.SpecialFolder.UserProfile));

        internal static string FilePath => Path.Combine(DirectoryPath, $"{CurrentPid}.json");

        private static int CurrentPid => Process.GetCurrentProcess().Id;

        internal static string ResolveDirectory(string overrideDir, string userProfile)
        {
            if (!string.IsNullOrWhiteSpace(overrideDir))
            {
                return overrideDir.Trim();
            }
            return Path.Combine(userProfile ?? string.Empty, ".unity-cli", "players");
        }

        /// <summary>The host a client should connect to for a listener bound on <paramref name="bindAddress"/>.</summary>
        internal static string ConnectHostFor(System.Net.IPAddress bindAddress)
        {
            if (bindAddress == null ||
                bindAddress.Equals(System.Net.IPAddress.Any) ||
                bindAddress.Equals(System.Net.IPAddress.Loopback))
            {
                return "127.0.0.1";
            }
            if (bindAddress.Equals(System.Net.IPAddress.IPv6Any) ||
                bindAddress.Equals(System.Net.IPAddress.IPv6Loopback))
            {
                return "::1";
            }
            return bindAddress.ToString();
        }

        internal static JObject BuildContent(
            int pid,
            string projectPath,
            string host,
            int port,
            int configuredPort,
            string unityVersion,
            string bridgeVersion,
            string applicationVersion,
            string productName,
            string state,
            double startedAt,
            double heartbeatAt)
        {
            return new JObject
            {
                ["schemaVersion"] = SchemaVersion,
                ["kind"] = "player",
                ["authToken"] = RuntimeAuthentication.Token,
                ["pid"] = pid,
                ["projectPath"] = projectPath,
                ["host"] = host,
                ["port"] = port,
                ["configuredPort"] = configuredPort,
                ["unityVersion"] = unityVersion,
                ["bridgeVersion"] = bridgeVersion,
                ["applicationVersion"] = applicationVersion,
                ["productName"] = productName,
                ["state"] = state,
                ["startedAt"] = startedAt,
                ["heartbeatAt"] = heartbeatAt,
            };
        }

        /// <summary>Publishes this Player's listener. Must be called on the main thread.</summary>
        internal static void Publish(string host, int port, int configuredPort)
        {
            try
            {
                var now = UnixNow();
                var content = BuildContent(
                    CurrentPid,
                    RuntimeStamp.ProjectPath ?? string.Empty,
                    host,
                    port,
                    configuredPort,
                    Application.unityVersion,
                    RuntimeStamp.BridgeVersion,
                    Application.version,
                    Application.productName,
                    "ready",
                    now,
                    now);
                lock (gate)
                {
                    current = content;
                    WriteLocked();
                }
                RemoveStaleLockfiles(DirectoryPath, RuntimeStamp.ProjectPath ?? string.Empty, CurrentPid);
                StartHeartbeat();
            }
            catch (Exception ex)
            {
                UnityEngine.Debug.LogWarning($"[unity-cli] Failed to write Player lockfile: {ex.Message}");
            }
        }

        internal static void Delete()
        {
            StopHeartbeat();
            lock (gate)
            {
                current = null;
                try
                {
                    File.Delete(FilePath);
                }
                catch (Exception ex)
                {
                    UnityEngine.Debug.LogWarning($"[unity-cli] Failed to delete Player lockfile: {ex.Message}");
                }
            }
        }

        /// <summary>
        /// Deletes lockfiles left behind for <paramref name="projectPath"/> by Player
        /// processes that no longer exist (crash / force quit). Live Players of the
        /// same project are left alone (the pid liveness check protects them).
        /// </summary>
        internal static int RemoveStaleLockfiles(string directory, string projectPath, int currentPid)
        {
            var removed = 0;
            if (!Directory.Exists(directory))
            {
                return removed;
            }
            foreach (var file in Directory.GetFiles(directory, "*.json"))
            {
                try
                {
                    var lockfile = JObject.Parse(File.ReadAllText(file));
                    var pid = lockfile.Value<int?>("pid") ?? 0;
                    var path = lockfile.Value<string>("projectPath");
                    if (pid == currentPid || !string.Equals(path, projectPath, StringComparison.OrdinalIgnoreCase))
                    {
                        continue;
                    }
                    if (!IsProcessAlive(pid))
                    {
                        File.Delete(file);
                        removed++;
                    }
                }
                catch (Exception)
                {
                    // A lockfile being rewritten by another Player is not ours to judge.
                }
            }
            return removed;
        }

        internal static bool IsProcessAlive(int pid)
        {
            if (pid <= 0)
            {
                return false;
            }
            try
            {
                using (var process = Process.GetProcessById(pid))
                {
                    return !process.HasExited;
                }
            }
            catch (ArgumentException)
            {
                return false;
            }
            catch (InvalidOperationException)
            {
                return false;
            }
        }

        private static void StartHeartbeat()
        {
            lock (gate)
            {
                heartbeatTimer?.Dispose();
                heartbeatTimer = new Timer(_ => Heartbeat(), null, HeartbeatIntervalMs, HeartbeatIntervalMs);
            }
        }

        private static void StopHeartbeat()
        {
            lock (gate)
            {
                heartbeatTimer?.Dispose();
                heartbeatTimer = null;
            }
        }

        private static void Heartbeat()
        {
            lock (gate)
            {
                if (current == null)
                {
                    return;
                }
                current["heartbeatAt"] = UnixNow();
                try
                {
                    WriteLocked();
                }
                catch (Exception)
                {
                    // Retried on the next tick; a missed heartbeat only matters after minutes.
                }
            }
        }

        private static void WriteLocked()
        {
            var directory = DirectoryPath;
            Directory.CreateDirectory(directory);
            WritePrivateFile(FilePath, current.ToString(Formatting.Indented));
        }

        [DllImport("libc", SetLastError = true)]
        private static extern int fchmod(int fd, uint mode);

        /// <summary>Same 0600-before-content atomic write as the Editor lockfile.</summary>
        internal static void WritePrivateFile(string target, string content)
        {
            var temp = target + "." + Guid.NewGuid().ToString("N") + ".tmp";
            try
            {
                using (var stream = new FileStream(temp, FileMode.CreateNew, FileAccess.Write, FileShare.None))
                {
                    if (Environment.OSVersion.Platform != PlatformID.Win32NT &&
                        fchmod(stream.SafeFileHandle.DangerousGetHandle().ToInt32(), 384 /* 0600 */) != 0)
                    {
                        throw new Win32Exception(Marshal.GetLastWin32Error(), "Cannot restrict Player token file permissions");
                    }
                    var bytes = Encoding.UTF8.GetBytes(content);
                    stream.Write(bytes, 0, bytes.Length);
                }
                if (File.Exists(target)) File.Replace(temp, target, null);
                else File.Move(temp, target);
            }
            finally
            {
                if (File.Exists(temp)) File.Delete(temp);
            }
        }

        private static double UnixNow()
        {
            return (DateTime.UtcNow - new DateTime(1970, 1, 1, 0, 0, 0, DateTimeKind.Utc)).TotalSeconds;
        }
    }
}
