using System;
using System.IO;
using System.Collections.Generic;
using System.Diagnostics;
using Newtonsoft.Json.Linq;
using UnityEditor;
using UnityEngine;
using UnityEditor.Recorder;
using UnityEditor.Recorder.Input;
using UnityEditor.Recorder.Encoder;
using UnityCliBridge.Core;
using UnityCliBridge.Helpers;
using UnityCliBridge.Logging;

namespace UnityCliBridge.Recorder
{
    /// <summary>
    /// Records Game View movies or PNG sequences with Unity Recorder.
    /// </summary>
    public static class VideoCaptureBackend
    {
        private static bool s_IsRecording;
        private static string s_RecordingId;
        private static string s_OutputPath;
        private static DateTime s_StartedAt;
        private static int s_Frames;
        private static string s_CaptureMode;
        private static int s_Fps;
        private static int s_Width;
        private static int s_Height;
        // Recorder integration (compiled only when the optional package is installed).
        private static RecorderController s_RecorderController;
        private static RecorderControllerSettings s_RecorderControllerSettings;
        private static RecorderSettings s_RecorderSettings;
        private static bool s_IsPngSequence;
        private static bool s_IncludeUI;
        private static double s_MaxDurationSec;
        private static bool s_AutoStopping;
        private static double s_LastCaptureTime;

        public static object Start(JObject parameters)
        {
            try
            {
                var timings = new Dictionary<string, double>(StringComparer.OrdinalIgnoreCase);
                var setupStopwatch = Stopwatch.StartNew();
                if (s_IsRecording)
                {
                    return new { error = "A recording session is already running.", recordingId = s_RecordingId };
                }

                s_CaptureMode = parameters["captureMode"]?.ToString() ?? "game";
                if (!IsValidCaptureMode(s_CaptureMode))
                {
                    return new { error = "Invalid capture mode. Must be 'game'", code = "E_INVALID_MODE" };
                }

                s_Width = parameters["width"]?.ToObject<int>() ?? 0;
                s_Height = parameters["height"]?.ToObject<int>() ?? 0;
                s_Fps = Math.Max(1, parameters["fps"]?.ToObject<int>() ?? 30);
                s_IncludeUI = parameters["includeUI"]?.ToObject<bool>() ?? true;
                s_MaxDurationSec = Math.Max(0, parameters["maxDurationSec"]?.ToObject<double>() ?? 0);

                // 固定保存先: <unityProjectRoot>/.unity/capture
                string format = parameters["format"]?.ToString() ?? "mp4";
                if (!IsValidFormat(format))
                {
                    return new { error = "Invalid format. Use 'mp4', 'webm' or 'png_sequence'", code = "E_INVALID_FORMAT" };
                }
                format = format.ToLowerInvariant();
#if UNITY_EDITOR_LINUX
                if (format == "mp4")
                    return new { error = "MP4 recording is not supported on Linux. Use 'webm' or 'png_sequence'.", code = "E_UNSUPPORTED_FORMAT" };
#endif
                if (!EditorApplication.isPlaying)
                    return new { error = "Recording requires Play mode.", code = "E_NOT_PLAYING" };

                s_IsPngSequence = format == "png_sequence";
                // 生成ファイルパスを固定で作成 (<unityProjectRoot>/.unity/capture)
                {
                    string timestamp = DateTime.Now.ToString("yyyy-MM-dd_HH-mm-ss") + "_" + Guid.NewGuid().ToString("N");
                    var projectRoot = CapturePathResolver.GetProjectRootFromAssetsPath(Application.dataPath);
                    var captureDir = CapturePathResolver.GetCaptureDirectory(projectRoot);
                    if (!Directory.Exists(captureDir)) Directory.CreateDirectory(captureDir);
                    string ext = s_IsPngSequence ? "" : "." + format;
                    s_OutputPath = CapturePathResolver.BuildCaptureFilePath(projectRoot, "video", s_CaptureMode, timestamp, ext);
                    if (s_IsPngSequence)
                        s_OutputPath = Path.Combine(s_OutputPath, "frame_0000.png");
                }

                // Guard: dimensions
                if (s_Width < 0 || s_Height < 0)
                {
                    return new { error = "Width/Height must be >= 0", code = "E_INVALID_SIZE" };
                }

                // 保存先ディレクトリを用意（Assets外も許可）
                var ioStopwatch = Stopwatch.StartNew();
                EnsureDirectory(s_OutputPath);
                ioStopwatch.Stop();
                timings["ioMs"] = ioStopwatch.Elapsed.TotalMilliseconds;
                // GameView capture through the optional Recorder backend.
                if (!string.Equals(s_CaptureMode, "game", StringComparison.OrdinalIgnoreCase))
                {
                    return new { error = "Unsupported capture mode for Recorder. Use 'game'", code = "E_UNSUPPORTED_MODE" };
                }

                // Recorder 設定
                s_RecorderControllerSettings = ScriptableObject.CreateInstance<RecorderControllerSettings>();
                s_RecorderController = new RecorderController(s_RecorderControllerSettings);
                var input = new GameViewInputSettings
                {
                    OutputWidth = s_Width > 0 ? s_Width : 1280,
                    OutputHeight = s_Height > 0 ? s_Height : 720
                };
                if (s_IsPngSequence)
                {
                    var images = ScriptableObject.CreateInstance<ImageRecorderSettings>();
                    images.OutputFormat = ImageRecorderSettings.ImageRecorderOutputFormat.PNG;
                    images.imageInputSettings = input;
                    s_RecorderSettings = images;
                }
                else
                {
                    var movie = ScriptableObject.CreateInstance<MovieRecorderSettings>();
                    movie.EncoderSettings = new CoreEncoderSettings
                    {
                        Codec = format == "webm" ? CoreEncoderSettings.OutputCodec.WEBM : CoreEncoderSettings.OutputCodec.MP4
                    };
                    movie.ImageInputSettings = input;
                    if (movie.AudioInputSettings != null)
                        movie.AudioInputSettings.PreserveAudio = true;
                    s_RecorderSettings = movie;
                }

                s_RecorderSettings.Enabled = true;
                // 出力先（プロジェクト直下 .unity/capture/<file>）に設定
                var fileNoExt = Path.GetFileNameWithoutExtension(s_OutputPath);
                s_RecorderSettings.FileNameGenerator.Root = OutputPath.Root.Project;
                {
                    string captureDir = Path.GetDirectoryName(s_OutputPath);
                    string leaf = "/.unity/capture";
                    try
                    {
                        if (!string.IsNullOrEmpty(captureDir))
                        {
                            leaf = Path.GetRelativePath(Path.GetFullPath(Path.Combine(Application.dataPath, "..")), captureDir);
                            if (Path.IsPathRooted(leaf)) leaf = ".unity/capture";
                        }
                    }
                    catch { leaf = ".unity/capture"; }
                    leaf = leaf.Replace('\\', '/');
                    if (!leaf.StartsWith("/")) leaf = "/" + leaf;
                    s_RecorderSettings.FileNameGenerator.Leaf = leaf;
                }
                s_RecorderSettings.FileNameGenerator.FileName = s_IsPngSequence ? "frame_" + DefaultWildcard.Frame : fileNoExt;
                s_RecorderSettings.FrameRate = s_Fps;

                // 収録動作パラメータ
                s_RecorderControllerSettings.FrameRatePlayback = FrameRatePlayback.Variable;
                s_RecorderControllerSettings.FrameRate = s_Fps;
                s_RecorderControllerSettings.CapFrameRate = false;
                s_RecorderControllerSettings.AddRecorderSettings(s_RecorderSettings);
                s_RecorderControllerSettings.SetRecordModeToManual();
                s_RecorderController.PrepareRecording();
                var startedOk = s_RecorderController.StartRecording();
                RecorderOptions.VerboseMode = true;
                if (!startedOk || !s_RecorderController.IsRecording())
                {
                    ReleaseRecorder();
                    return new { error = "Recorder could not start with the requested format and settings. Check the Unity console.", code = "E_RECORDING_START_FAILED" };
                }
                s_LastCaptureTime = EditorApplication.timeSinceStartup;
                EditorApplication.update -= OnEditorUpdate;
                EditorApplication.update += OnEditorUpdate;

                s_RecordingId = Guid.NewGuid().ToString("N");
                s_StartedAt = DateTime.UtcNow;
                s_Frames = 0;
                s_IsRecording = true;
                setupStopwatch.Stop();
                timings["setupMs"] = setupStopwatch.Elapsed.TotalMilliseconds;

                // Start session
                return AttachTimings(JObject.FromObject(new
                {
                    recordingId = s_RecordingId,
                    outputPath = s_OutputPath,
                    captureMode = s_CaptureMode,
                    fps = s_Fps,
                    width = s_Width,
                    height = s_Height,
                    startedAt = s_StartedAt.ToString("o"),
                    note = "Recording started. outputPath is the planned file path until capture completes.",
                    isRecording = s_RecorderController.IsRecording()
                }), timings);
            }
            catch (Exception ex)
            {
                ReleaseRecorder();
                BridgeLogger.LogError("VideoCaptureHandler", $"Start error: {ex.Message}");
                return new { error = $"Failed to start recording: {ex.Message}", code = "E_UNKNOWN" };
            }
        }

        public static object Stop(JObject _)
        {
            try
            {
                var timings = new Dictionary<string, double>(StringComparer.OrdinalIgnoreCase);
                if (!s_IsRecording)
                {
                    return new { error = "No active recording session." };
                }

                var id = s_RecordingId;
                var path = s_OutputPath;
                var started = s_StartedAt;
                var frames = s_Frames;
                var mode = s_CaptureMode;
                var fps = s_Fps;

                s_IsRecording = false;
                s_RecordingId = null;
                // detach update
                EditorApplication.update -= OnEditorUpdate;
                // Finalize encoding before reporting an output file.
                var stopStopwatch = Stopwatch.StartNew();
                try
                {
                    s_RecorderController?.StopRecording();
                }
                finally
                {
                    ReleaseRecorder();
                }
                stopStopwatch.Stop();
                timings["stopRecorderMs"] = stopStopwatch.Elapsed.TotalMilliseconds;
                s_AutoStopping = false;

                double duration = (DateTime.UtcNow - started).TotalSeconds;
                if (s_IsPngSequence)
                {
                    var files = Directory.GetFiles(Path.GetDirectoryName(path), "frame_*.png");
                    Array.Sort(files, StringComparer.Ordinal);
                    path = files.Length > 0 ? files[0] : null;
                }
                if (string.IsNullOrEmpty(path) || !File.Exists(path) || new FileInfo(path).Length == 0)
                    return new { error = "Recording stopped without producing an output file.", code = "E_RECORDING_OUTPUT_MISSING", recordingId = id };

                return AttachTimings(JObject.FromObject(new
                {
                    recordingId = id,
                    outputPath = path,
                    captureMode = mode,
                    durationSec = Math.Max(0, duration),
                    frames = frames,
                    fps = fps,
                    note = "Recording stopped (Recorder)."
                }), timings);
            }
            catch (Exception ex)
            {
                BridgeLogger.LogError("VideoCaptureHandler", $"Stop error: {ex.Message}");
                return new { error = $"Failed to stop recording: {ex.Message}" };
            }
        }

        public static object Status(JObject _)
        {
            try
            {
                var timings = new Dictionary<string, double>(StringComparer.OrdinalIgnoreCase);
                if (!s_IsRecording)
                {
                    timings["queryMs"] = 0;
                    return AttachTimings(JObject.FromObject(new { isRecording = false }), timings);
                }

                double elapsed = (DateTime.UtcNow - s_StartedAt).TotalSeconds;
                timings["queryMs"] = 0;
                return AttachTimings(JObject.FromObject(new
                {
                    isRecording = true,
                    recordingId = s_RecordingId,
                    outputPath = s_OutputPath,
                    captureMode = s_CaptureMode,
                    elapsedSec = Math.Max(0, elapsed),
                    frames = s_Frames,
                    fps = s_Fps
                }), timings);
            }
            catch (Exception ex)
            {
                BridgeLogger.LogError("VideoCaptureHandler", $"Status error: {ex.Message}");
                return new { error = $"Failed to get recording status: {ex.Message}" };
            }
        }

        private static bool IsValidCaptureMode(string mode)
        {
            // 現段階では GameView のみ対応
            return mode == "game";
        }

        private static void ReleaseRecorder()
        {
            EditorApplication.update -= OnEditorUpdate;
            s_IsRecording = false;
            s_AutoStopping = false;
            s_RecordingId = null;
            try { s_RecorderController?.StopRecording(); }
            catch (Exception ex) { BridgeLogger.LogWarning("VideoCaptureHandler", $"Recorder cleanup: {ex.Message}"); }
            s_RecorderController = null;
            if (s_RecorderSettings != null) UnityEngine.Object.DestroyImmediate(s_RecorderSettings);
            if (s_RecorderControllerSettings != null) UnityEngine.Object.DestroyImmediate(s_RecorderControllerSettings);
            s_RecorderSettings = null;
            s_RecorderControllerSettings = null;
        }

        private static bool IsValidFormat(string fmt)
        {
            if (string.IsNullOrEmpty(fmt)) return false;
            fmt = fmt.ToLowerInvariant();
            return fmt == "mp4" || fmt == "webm" || fmt == "png_sequence";
        }

        private static void EnsureDirectory(string outputPath)
        {
            var dir = Path.GetDirectoryName(outputPath);
            if (!string.IsNullOrEmpty(dir) && !Directory.Exists(dir))
            {
                Directory.CreateDirectory(dir);
            }
        }

        private static void OnEditorUpdate()
        {
            if (!s_IsRecording) return;
            double now = EditorApplication.timeSinceStartup;
            double interval = 1.0 / Math.Max(1, s_Fps);
            if (now - s_LastCaptureTime + 1e-6 < interval) return;
            s_LastCaptureTime = now;
            // 期待フレーム数（単純計数）
            s_Frames++;

            // Auto stop by duration
            if (!s_AutoStopping && s_MaxDurationSec > 0)
            {
                double elapsed = (DateTime.UtcNow - s_StartedAt).TotalSeconds;
                if (elapsed >= s_MaxDurationSec)
                {
                    s_AutoStopping = true;
                    // Not delayCall: a background Editor does not pump it, so a
                    // recording with maxDurationSec would never stop on its own.
                    EditorUpdateScheduler.OnNextUpdate(() => {
                        try { Stop(null); } catch { /* ignore */ }
                    });
                }
            }
        }

        private static JObject AttachTimings(JObject payload, IDictionary<string, double> timings)
        {
            if (payload == null || timings == null || timings.Count == 0)
            {
                return payload;
            }

            foreach (var pair in timings)
            {
                if (string.IsNullOrWhiteSpace(pair.Key) || double.IsNaN(pair.Value) || double.IsInfinity(pair.Value) || pair.Value < 0)
                {
                    continue;
                }

                BridgeCommandStats.RecordStageDuration(ToStageKey(pair.Key), pair.Value);
            }

            return payload;
        }

        private static string ToStageKey(string key)
        {
            if (string.IsNullOrWhiteSpace(key))
            {
                return key;
            }

            var trimmed = key.Trim();
            if (trimmed.EndsWith("Ms", StringComparison.OrdinalIgnoreCase))
            {
                trimmed = trimmed.Substring(0, trimmed.Length - 2);
            }

            return trimmed.Replace(" ", "_").ToLowerInvariant() + "_ms";
        }

        // 反射ユーティリティは不要になったため削除
    }
}
