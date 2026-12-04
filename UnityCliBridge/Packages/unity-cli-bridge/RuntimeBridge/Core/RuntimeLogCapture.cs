using System;
using System.Collections.Generic;
using UnityEngine;

namespace UnityCliBridge.RuntimeBridge
{
    /// <summary>
    /// Runtime counterpart of the Editor bridge's LogCapture
    /// (Editor/Logging/LogCapture.cs): subscribes to
    /// Application.logMessageReceived and keeps the last 1000 entries.
    /// Unlike the Editor version there is no static constructor side effect;
    /// the bridge host starts capture explicitly when it starts.
    /// </summary>
    internal static class RuntimeLogCapture
    {
        private static readonly object lockObj = new object();
        private static readonly Queue<LogEntry> logQueue = new Queue<LogEntry>();
        private const int MaxLogs = 1000;
        private static bool isCapturing;

        internal struct LogEntry
        {
            public string message;
            public string stackTrace;
            public LogType logType;
            public DateTime timestamp;
        }

        internal static void StartCapture()
        {
            if (isCapturing) return;
            Application.logMessageReceived += HandleLog;
            isCapturing = true;
        }

        internal static void StopCapture()
        {
            if (!isCapturing) return;
            Application.logMessageReceived -= HandleLog;
            isCapturing = false;
        }

        private static void HandleLog(string logString, string stackTrace, LogType type)
        {
            lock (lockObj)
            {
                logQueue.Enqueue(new LogEntry
                {
                    message = logString,
                    stackTrace = stackTrace,
                    logType = type,
                    timestamp = DateTime.Now
                });
                while (logQueue.Count > MaxLogs)
                {
                    logQueue.Dequeue();
                }
            }
        }

        /// <summary>Most recent first, same ordering as the Editor LogCapture.</summary>
        internal static List<LogEntry> GetLogs(int count = 100, LogType? filterType = null)
        {
            lock (lockObj)
            {
                var result = new List<LogEntry>();
                var logs = logQueue.ToArray();
                for (int i = logs.Length - 1; i >= 0 && result.Count < count; i--)
                {
                    if (filterType == null || logs[i].logType == filterType.Value)
                    {
                        result.Add(logs[i]);
                    }
                }
                return result;
            }
        }

        internal static void ClearLogs()
        {
            lock (lockObj)
            {
                logQueue.Clear();
            }
        }
    }
}
