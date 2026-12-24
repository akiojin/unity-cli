using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.Sockets;
using System.Runtime.CompilerServices;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using Newtonsoft.Json;
using UnityEngine;
using UnityEngine.Scripting;

namespace UnityCliBridge.RuntimeBridge
{
    /// <summary>
    /// Player runtime bridge host (Issue #577, design §3/§4). Mirrors the
    /// Editor bridge's transport — TCP listener, 4-byte big-endian length
    /// prefixed UTF-8 JSON, per-process token auth, lockfile discovery —
    /// with the Player-specific differences from the design:
    /// commands are pumped from a hidden DontDestroyOnLoad MonoBehaviour's
    /// Update() with an 8ms per-frame budget (§4.4), the bridge only starts
    /// in Development Builds unless explicitly allowed (§4.3), and the
    /// discovery lockfile goes to ~/.unity-cli/players/ (§4.1).
    /// This whole assembly is compiled out unless UNITY_CLI_RUNTIME is
    /// defined (asmdef defineConstraints).
    /// </summary>
    // [Preserve]: nothing in game code references this class — it is only
    // reached through RuntimeInitializeOnLoadMethod — so Managed Stripping
    // must be told to keep it (the RuntimeBridge/link.xml template covers
    // user tool assemblies; this attribute covers the bridge itself).
    [Preserve]
    internal sealed class RuntimeBridgeHost : MonoBehaviour
    {
        internal const int DefaultPort = 6400;
        internal const int PortFallbackRange = 20;
        private const double FrameBudgetSeconds = 0.008; // design §4.4: 8ms

        private static bool bootstrapCreated;

        private TcpListener tcpListener;
        private CancellationTokenSource cancellationTokenSource;
        private Task listenerTask;
        private int activeClientCount;
        private int boundPort;
        private int configuredPort = DefaultPort;
        private string currentHost = "localhost";
        private IPAddress bindAddress = IPAddress.Loopback;
        private RuntimeToolRegistry registry;
        private bool screenshotInFlight;
        private bool shutdownStarted;

        private readonly Queue<(RuntimeCommand command, TcpClient client)> commandQueue =
            new Queue<(RuntimeCommand, TcpClient)>();
        private readonly object queueLock = new object();

        private static readonly ConditionalWeakTable<NetworkStream, SemaphoreSlim> SendGates =
            new ConditionalWeakTable<NetworkStream, SemaphoreSlim>();

        // ----- lifecycle -----

        [RuntimeInitializeOnLoadMethod(RuntimeInitializeLoadType.AfterSceneLoad)]
        private static void Bootstrap()
        {
            if (bootstrapCreated || UnityCliRuntime.DisableStartup) return;
            // The asmdef already keeps this assembly out of non-Development
            // Players (Issue #581); this is the runtime half of the same rule.
            if (!Debug.isDebugBuild)
            {
                Debug.Log("[unity-cli] Runtime bridge not started: this is not a Development Build.");
                return;
            }
            bootstrapCreated = true;
            var host = new GameObject("UnityCliRuntimeBridge") { hideFlags = HideFlags.HideAndDontSave };
            DontDestroyOnLoad(host);
            host.AddComponent<RuntimeBridgeHost>();
        }

        private void Awake()
        {
            registry = RuntimeToolRegistry.Build();
            foreach (var warning in registry.Warnings)
            {
                Debug.LogWarning($"[unity-cli] {warning}");
            }
            RuntimeLogCapture.StartCapture();
            Application.quitting += OnQuitting;
            ResolveEndpoint();
            StartTcpListener();
        }

        private void OnDestroy()
        {
            Shutdown();
        }

        private void OnQuitting()
        {
            Shutdown();
        }

        private void Shutdown()
        {
            if (shutdownStarted) return;
            shutdownStarted = true;
            bootstrapCreated = false;
            FrameTrace.Reset();
            Application.quitting -= OnQuitting;
            StopTcpListener();
#if !UNITY_ANDROID || UNITY_EDITOR
            PlayerLockfile.Delete();
#endif
            RuntimeLogCapture.StopCapture();
        }

        // ----- endpoint resolution (mirrors the Editor bridge) -----

        private void ResolveEndpoint()
        {
            currentHost = "localhost";
            configuredPort = DefaultPort;
            bindAddress = IPAddress.Loopback;
            try
            {
                // Load the build stamp on the Unity thread even with an explicit port.
                // The first mobile auth check otherwise calls Resources.Load on a socket worker.
                var stampedPort = RuntimeStamp.ConfiguredPort;
                var resolved = ResolveHostAndPort(
                    UnityCliRuntime.BindHost,
                    UnityCliRuntime.Port == 0 ? stampedPort : UnityCliRuntime.Port,
                    Environment.GetEnvironmentVariable("UNITY_CLI_HOST"),
                    Environment.GetEnvironmentVariable("UNITY_CLI_PORT"),
                    Environment.GetEnvironmentVariable("UNITY_CLI_PORT_OVERRIDE"));
                currentHost = resolved.host;
                configuredPort = resolved.port;
                bindAddress = ResolveBindAddress(resolved.host);
            }
            catch (Exception ex)
            {
                Debug.LogWarning($"[unity-cli] Endpoint resolution failed: {ex.Message}. Using defaults.");
            }
        }

        internal static (string host, int port) ResolveHostAndPort(
            string configuredHost, int configuredPortValue,
            string envHostValue, string envPortValue, string envPortOverrideValue)
        {
            var host = string.IsNullOrWhiteSpace(envHostValue)
                ? (string.IsNullOrWhiteSpace(configuredHost) ? "localhost" : configuredHost.Trim())
                : envHostValue.Trim();

            var port = configuredPortValue > 0 && configuredPortValue < 65536 ? configuredPortValue : DefaultPort;
            var rawPort = !string.IsNullOrWhiteSpace(envPortOverrideValue) ? envPortOverrideValue : envPortValue;
            if (!string.IsNullOrWhiteSpace(rawPort) && int.TryParse(rawPort, out var parsedPort) && parsedPort > 0 && parsedPort < 65536)
            {
                port = parsedPort;
            }
            return (host, port);
        }

        private static IPAddress ResolveBindAddress(string host)
        {
            try
            {
                if (string.IsNullOrWhiteSpace(host) || host.Equals("localhost", StringComparison.OrdinalIgnoreCase))
                {
                    return IPAddress.Loopback;
                }
                if (host == "*" || host == "0.0.0.0") return IPAddress.Any;
                if (host == "::") return IPAddress.IPv6Any;
                if (host == "::1") return IPAddress.IPv6Loopback;
                if (IPAddress.TryParse(host, out var ip)) return ip;
                var addrs = Dns.GetHostAddresses(host);
                var ipv4 = addrs.FirstOrDefault(a => a.AddressFamily == AddressFamily.InterNetwork);
                return ipv4 ?? addrs.FirstOrDefault() ?? IPAddress.Loopback;
            }
            catch
            {
                return IPAddress.Loopback;
            }
        }

        internal static void WarnIfNonLoopback(IPAddress address)
        {
            if (!IPAddress.IsLoopback(address))
                Debug.LogWarning($"[unity-cli] TCP listener is bound to non-loopback address {address}. " +
                    "Authentication tokens travel in plaintext; use a trusted network or secure tunnel.");
        }

        // ----- listener -----

        private void StartTcpListener()
        {
            try
            {
                TcpListener listener = null;
                SocketException lastError = null;
                for (var offset = 0; offset <= PortFallbackRange; offset++)
                {
                    var port = configuredPort + offset;
                    if (port > 65535) break;
                    var attempt = new TcpListener(bindAddress, port);
                    if (Application.platform == RuntimePlatform.WindowsPlayer)
                    {
                        attempt.ExclusiveAddressUse = true;
                    }
                    try
                    {
                        attempt.Start();
                        listener = attempt;
                        break;
                    }
                    catch (SocketException ex) when (ex.SocketErrorCode == SocketError.AddressAlreadyInUse)
                    {
                        lastError = ex;
                        Debug.LogWarning($"[unity-cli] Port {port} is already in use; trying the next port.");
                    }
                }

                if (listener == null)
                {
                    Debug.LogError($"[unity-cli] Failed to start TCP listener: ports {configuredPort}-{configuredPort + PortFallbackRange} are in use ({lastError?.Message}).");
                    return;
                }

                cancellationTokenSource = new CancellationTokenSource();
                tcpListener = listener;
                boundPort = ((IPEndPoint)listener.LocalEndpoint).Port;
                if (boundPort != configuredPort)
                {
                    Debug.LogWarning($"[unity-cli] Configured port {configuredPort} is in use; listening on {boundPort} instead.");
                }
                Debug.Log($"[unity-cli] Runtime bridge listening on {bindAddress}:{boundPort} (host={currentHost})");
                WarnIfNonLoopback(bindAddress);

#if !UNITY_ANDROID || UNITY_EDITOR
                // Android discovery uses the host build record. Its user profile may be read-only.
                PlayerLockfile.Publish(PlayerLockfile.ConnectHostFor(bindAddress), boundPort, configuredPort);
#endif
                listenerTask = Task.Run(() => AcceptConnectionsAsync(cancellationTokenSource.Token));
            }
            catch (Exception ex)
            {
                Debug.LogError($"[unity-cli] Unexpected error starting TCP listener: {ex}");
            }
        }

        private void StopTcpListener()
        {
            try
            {
                cancellationTokenSource?.Cancel();
                tcpListener?.Stop();
                listenerTask?.Wait(TimeSpan.FromSeconds(1));
                tcpListener = null;
                cancellationTokenSource = null;
                listenerTask = null;
                Interlocked.Exchange(ref activeClientCount, 0);
                lock (queueLock)
                {
                    commandQueue.Clear();
                }
            }
            catch (Exception ex)
            {
                Debug.LogError($"[unity-cli] Error stopping TCP listener: {ex}");
            }
        }

        private async Task AcceptConnectionsAsync(CancellationToken cancellationToken)
        {
            while (!cancellationToken.IsCancellationRequested)
            {
                try
                {
                    var tcpClient = await AcceptClientAsync(tcpListener, cancellationToken);
                    if (tcpClient != null)
                    {
                        Interlocked.Increment(ref activeClientCount);
                        _ = Task.Run(() => HandleClientAsync(tcpClient, cancellationToken));
                    }
                }
                catch (ObjectDisposedException)
                {
                    break;
                }
                catch (Exception ex)
                {
                    if (!cancellationToken.IsCancellationRequested)
                    {
                        Debug.LogError($"[unity-cli] Error accepting connection: {ex}");
                    }
                }
            }
        }

        private static async Task<TcpClient> AcceptClientAsync(TcpListener listener, CancellationToken cancellationToken)
        {
            using (cancellationToken.Register(() => listener.Stop()))
            {
                try
                {
                    return await listener.AcceptTcpClientAsync();
                }
                catch (ObjectDisposedException) when (cancellationToken.IsCancellationRequested)
                {
                    return null;
                }
            }
        }

        private async Task HandleClientAsync(TcpClient client, CancellationToken cancellationToken)
        {
            try
            {
                client.ReceiveTimeout = 30000;
                client.SendTimeout = 30000;

                var buffer = new byte[4096];
                var stream = client.GetStream();
                var messageBuffer = new List<byte>();

                while (!cancellationToken.IsCancellationRequested)
                {
                    var bytesRead = await stream.ReadAsync(buffer, 0, buffer.Length, cancellationToken);
                    if (bytesRead == 0) break;

                    for (int i = 0; i < bytesRead; i++) messageBuffer.Add(buffer[i]);

                    while (messageBuffer.Count >= 4)
                    {
                        var lengthBytes = messageBuffer.GetRange(0, 4).ToArray();
                        if (BitConverter.IsLittleEndian) Array.Reverse(lengthBytes);
                        var messageLength = BitConverter.ToInt32(lengthBytes, 0);
                        if (messageLength < 0) return;

                        if (messageBuffer.Count < 4 + messageLength) break;

                        var messageBytes = messageBuffer.GetRange(4, messageLength).ToArray();
                        messageBuffer.RemoveRange(0, 4 + messageLength);
                        var json = Encoding.UTF8.GetString(messageBytes);

                        try
                        {
                            if (json.Trim().ToLower() == "ping")
                            {
                                var pongResponse = RuntimeAuthentication.IsAuthorized(null)
                                    ? RuntimeResponse.Pong()
                                    : RuntimeResponse.ErrorResult(null, "Authentication required", "UNAUTHORIZED");
                                if (!await TrySendFramedMessage(stream, pongResponse, cancellationToken)) return;
                                continue;
                            }

                            var command = JsonConvert.DeserializeObject<RuntimeCommand>(json);
                            if (command == null)
                            {
                                var errorResponse = RuntimeResponse.ErrorResult(null, "Invalid command format", "PARSE_ERROR");
                                if (!await TrySendFramedMessage(stream, errorResponse, cancellationToken)) return;
                                continue;
                            }
                            if (!RuntimeAuthentication.IsAuthorized(command.AuthToken))
                            {
                                var unauthorized = RuntimeResponse.ErrorResult(command.Id,
                                    "Missing or invalid authentication token", "UNAUTHORIZED");
                                if (!await TrySendFramedMessage(stream, unauthorized, cancellationToken)) return;
                                continue;
                            }
                            lock (queueLock)
                            {
                                commandQueue.Enqueue((command, client));
                            }
                        }
                        catch (JsonException ex)
                        {
                            var errorResponse = RuntimeResponse.ErrorResult(null, $"JSON parsing error: {ex.Message}", "JSON_ERROR");
                            if (!await TrySendFramedMessage(stream, errorResponse, cancellationToken)) return;
                        }
                    }
                }
            }
            catch (Exception ex)
            {
                if (!cancellationToken.IsCancellationRequested && !IsExpectedDisconnect(ex))
                {
                    Debug.LogError($"[unity-cli] Client handler error: {ex}");
                }
            }
            finally
            {
                RemoveQueuedCommandsForClient(client);
                client?.Close();
                var remaining = Interlocked.Decrement(ref activeClientCount);
                if (remaining < 0) Interlocked.Exchange(ref activeClientCount, 0);
            }
        }

        // ----- main-thread pump (design §4.4: 8ms frame budget) -----

        private double bridgeMs;

        private void FixedUpdate() => FrameTrace.FixedTick();
        private void LateUpdate() => FrameTrace.Sample(bridgeMs);

        private void Update()
        {
            double start = FrameTrace.Now;
            PumpCommands();
            bridgeMs = FrameTrace.Now - start;
        }

        private void PumpCommands()
        {
            if (screenshotInFlight) return;
            var deadline = Time.realtimeSinceStartup + (float)FrameBudgetSeconds;
            while (Time.realtimeSinceStartup < deadline)
            {
                (RuntimeCommand command, TcpClient client) item;
                lock (queueLock)
                {
                    if (commandQueue.Count == 0) return;
                    item = commandQueue.Dequeue();
                }
                if (!ProcessCommand(item.command, item.client)) return; // screenshot deferred to coroutine
                // At least one command per frame even if it overruns the budget.
                if (commandQueue.Count == 0) return;
            }
        }

        /// <returns>false when processing continues asynchronously (screenshot).</returns>
        private bool ProcessCommand(RuntimeCommand command, TcpClient client)
        {
            if (!TryGetWritableStream(client, out var stream))
            {
                Debug.LogWarning($"[unity-cli] Skipping command {command?.Id}:{(command?.Type ?? "(null)")} because the client stream is not writable");
                return true;
            }

            var type = command?.Type ?? string.Empty;
            if (string.Equals(type, "take_screenshot", StringComparison.OrdinalIgnoreCase))
            {
                screenshotInFlight = true;
                StartCoroutine(CaptureScreenshotAndRespond(command, stream));
                return false;
            }

            string response;
            try
            {
                response = RuntimeCommandRouter.Handle(command, registry);
            }
            catch (Exception ex)
            {
                Debug.LogError($"[unity-cli] Error processing command {command}: {ex}");
                response = RuntimeResponse.ErrorResult(command.Id, $"Internal error: {ex.Message}", "INTERNAL_ERROR",
                    new { commandType = command.Type, stackTrace = ex.StackTrace });
            }
            var sent = SendFramedMessageBlocking(stream, response);
            if (sent && string.Equals(type, "quit_player", StringComparison.OrdinalIgnoreCase))
            {
                StartCoroutine(QuitAfterResponse());
            }
            return true;
        }

        private IEnumerator CaptureScreenshotAndRespond(RuntimeCommand command, NetworkStream stream)
        {
            yield return new WaitForEndOfFrame();
            double captureStart = FrameTrace.Now;
            string response;
            Texture2D texture = null;
            try
            {
                var superSize = command.Parameters?["superSize"]?.ToObject<int>() ?? 1;
                if (superSize < 1) superSize = 1;
                if (superSize > 4) superSize = 4;
                texture = ScreenCapture.CaptureScreenshotAsTexture(superSize);
                var png = texture.EncodeToPNG();
                response = RuntimeResponse.SuccessResult(command.Id, new
                {
                    format = "png",
                    width = texture.width,
                    height = texture.height,
                    data = Convert.ToBase64String(png)
                });
            }
            catch (Exception ex)
            {
                response = RuntimeResponse.ErrorResult(command.Id, $"Screenshot capture failed: {ex.Message}", "SCREENSHOT_FAILED",
                    new { commandType = command.Type });
            }
            finally
            {
                if (texture != null) Destroy(texture);
            }
            SendFramedMessageBlocking(stream, response);
            FrameTrace.Capture(FrameTrace.Now - captureStart);
            screenshotInFlight = false;
        }

        private IEnumerator QuitAfterResponse()
        {
            // Give the response frame a moment to flush before quitting.
            yield return new WaitForSecondsRealtime(0.25f);
            Application.Quit();
        }

        // ----- framing / send (mirrors the Editor host) -----

        private static bool SendFramedMessageBlocking(NetworkStream stream, string message)
        {
            // Main-thread send: the async Editor version cannot be awaited
            // from Update(); responses are small and the stream is local.
            if (stream == null || !stream.CanWrite) return false;
            var sendGate = SendGates.GetValue(stream, _ => new SemaphoreSlim(1, 1));
            var entered = false;
            try
            {
                sendGate.Wait();
                entered = true;
                var messageBytes = Encoding.UTF8.GetBytes(message);
                var lengthBytes = BitConverter.GetBytes(messageBytes.Length);
                if (BitConverter.IsLittleEndian) Array.Reverse(lengthBytes);
                stream.Write(lengthBytes, 0, 4);
                stream.Write(messageBytes, 0, messageBytes.Length);
                stream.Flush();
                return true;
            }
            catch (Exception ex) when (IsExpectedDisconnect(ex))
            {
                return false;
            }
            catch (Exception ex)
            {
                Debug.LogError($"[unity-cli] Send error: {ex}");
                return false;
            }
            finally
            {
                if (entered) sendGate.Release();
            }
        }

        private static async Task<bool> TrySendFramedMessage(NetworkStream stream, string message, CancellationToken cancellationToken)
        {
            if (stream == null || !stream.CanWrite) return false;
            var sendGate = SendGates.GetValue(stream, _ => new SemaphoreSlim(1, 1));
            var entered = false;
            try
            {
                await sendGate.WaitAsync(cancellationToken).ConfigureAwait(false);
                entered = true;
                var messageBytes = Encoding.UTF8.GetBytes(message);
                var lengthBytes = BitConverter.GetBytes(messageBytes.Length);
                if (BitConverter.IsLittleEndian) Array.Reverse(lengthBytes);
                await stream.WriteAsync(lengthBytes, 0, 4, cancellationToken).ConfigureAwait(false);
                await stream.WriteAsync(messageBytes, 0, messageBytes.Length, cancellationToken).ConfigureAwait(false);
                await stream.FlushAsync(cancellationToken).ConfigureAwait(false);
                return true;
            }
            catch (Exception ex) when (cancellationToken.IsCancellationRequested || IsExpectedDisconnect(ex))
            {
                return false;
            }
            catch (Exception ex)
            {
                Debug.LogError($"[unity-cli] Send error: {ex}");
                return false;
            }
            finally
            {
                if (entered) sendGate.Release();
            }
        }

        internal static bool TryGetWritableStream(TcpClient client, out NetworkStream stream)
        {
            stream = null;
            if (client == null) return false;
            try
            {
                stream = client.GetStream();
                return stream != null && stream.CanWrite;
            }
            catch (ObjectDisposedException) { return false; }
            catch (InvalidOperationException) { return false; }
            catch (IOException) { return false; }
            catch (SocketException) { return false; }
        }

        internal static bool IsExpectedDisconnect(Exception ex)
        {
            if (ex == null) return false;
            if (ex is OperationCanceledException) return true;
            if (ex is ObjectDisposedException) return true;
            if (ex is SocketException socketException)
            {
                switch (socketException.SocketErrorCode)
                {
                    case SocketError.ConnectionReset:
                    case SocketError.ConnectionAborted:
                    case SocketError.Shutdown:
                    case SocketError.NotConnected:
                    case SocketError.OperationAborted:
                    case SocketError.Interrupted:
                        return true;
                }
                return false;
            }
            if (ex is IOException ioException && ioException.InnerException != null)
            {
                return IsExpectedDisconnect(ioException.InnerException);
            }
            return ex.InnerException != null && IsExpectedDisconnect(ex.InnerException);
        }

        private int RemoveQueuedCommandsForClient(TcpClient client)
        {
            if (client == null) return 0;
            lock (queueLock)
            {
                if (commandQueue.Count == 0) return 0;
                var dropped = 0;
                var retained = new Queue<(RuntimeCommand command, TcpClient client)>(commandQueue.Count);
                while (commandQueue.Count > 0)
                {
                    var item = commandQueue.Dequeue();
                    if (ReferenceEquals(item.client, client)) { dropped++; continue; }
                    retained.Enqueue(item);
                }
                while (retained.Count > 0) commandQueue.Enqueue(retained.Dequeue());
                return dropped;
            }
        }
    }
}
