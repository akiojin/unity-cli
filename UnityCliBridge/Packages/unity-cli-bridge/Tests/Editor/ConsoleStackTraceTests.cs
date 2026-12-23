using System;
using System.Linq;
using System.Reflection;
using System.Text.RegularExpressions;
using Newtonsoft.Json.Linq;
using NUnit.Framework;
using UnityEditor;
using UnityEngine;
using UnityEngine.TestTools;
using UnityCliBridge.Handlers;

namespace UnityCliBridge.Tests.Editor
{
    /// <summary>read_console separates the message from the stack trace (#696).</summary>
    public class ConsoleStackTraceTests
    {
        private const BindingFlags StaticFlags = BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic;
        private const string ThisFile = nameof(ConsoleStackTraceTests) + ".cs";
        private const string SingleLine = "trace-696 single";
        // Lines that look like frames, a blank line and non-ASCII text must all stay in the message.
        private const string MultiLine = "trace-696 複数行😀\nsecond line\n\nat the third line\nsee (at home)\nUnityEngine.Fake last";
        private static readonly Type Entries = typeof(EditorApplication).Assembly.GetType("UnityEditor.LogEntries");
        private int previousFlags;
        private string previousFilter;
        private StackTraceLogType previousLogTrace;
        private StackTraceLogType previousExceptionTrace;

        [SetUp]
        public void SetUp()
        {
            previousFlags = (int)Entries.GetProperty("consoleFlags", StaticFlags).GetValue(null);
            previousFilter = (string)Entries.GetMethod("GetFilteringText", StaticFlags).Invoke(null, null);
            previousLogTrace = Application.GetStackTraceLogType(LogType.Log);
            previousExceptionTrace = Application.GetStackTraceLogType(LogType.Exception);
            // Show every severity, without collapsing identical entries.
            Entries.GetProperty("consoleFlags", StaticFlags).SetValue(null, (previousFlags | (7 << 7)) & ~1);
            Entries.GetMethod("SetFilteringText", StaticFlags).Invoke(null, new object[] { "" });
            Application.SetStackTraceLogType(LogType.Log, StackTraceLogType.ScriptOnly);
            Application.SetStackTraceLogType(LogType.Exception, StackTraceLogType.ScriptOnly);
        }

        [TearDown]
        public void TearDown()
        {
            Application.SetStackTraceLogType(LogType.Log, previousLogTrace);
            Application.SetStackTraceLogType(LogType.Exception, previousExceptionTrace);
            Entries.GetProperty("consoleFlags", StaticFlags).SetValue(null, previousFlags);
            Entries.GetMethod("SetFilteringText", StaticFlags).Invoke(null, new object[] { previousFilter });
        }

        [Test]
        public void ObjectFormats_SeparateMessageAndTrace(
            [Values("compact", "json", "detailed", null)] string format,
            [Values(true, false, null)] bool? includeStackTrace,
            [Values(SingleLine, MultiLine)] string message)
        {
            Debug.Log(message);

            var entry = (JObject)ReadLatest("trace-696", format, includeStackTrace);

            Assert.AreEqual(message, entry.Value<string>("message"));
            if (entry.ContainsKey("formattedCompact"))
                Assert.AreEqual($"[Log] {message}", entry.Value<string>("formattedCompact"));
            if (includeStackTrace == true)
                AssertTrace(entry.Value<string>("stackTrace"), message);
            else
                Assert.IsFalse(entry.ContainsKey("stackTrace"), entry.ToString());
        }

        [Test]
        public void Plain_ReturnsOnlyTheMessage(
            [Values(true, false, null)] bool? includeStackTrace,
            [Values(SingleLine, MultiLine)] string message)
        {
            Debug.Log(message);
            Assert.AreEqual(message, ReadLatest("trace-696", "plain", includeStackTrace).Value<string>());
        }

        [Test]
        public void GroupedEntries_SeparateMessageAndTrace()
        {
            Debug.Log(MultiLine);
            var result = Read("trace-696", "compact", true, "type");
            var entry = result["groupedLogs"]["Log"][0];
            Assert.AreEqual(MultiLine, entry.Value<string>("message"));
            AssertTrace(entry.Value<string>("stackTrace"), MultiLine);
        }

        [Test]
        public void Exception_KeepsEveryMessageLine()
        {
            LogAssert.Expect(LogType.Exception, new Regex("trace-696 thrown"));
            try { throw new InvalidOperationException("trace-696 thrown\nsecond line"); }
            catch (Exception ex) { Debug.LogException(ex); }

            var entry = ReadLatest("trace-696", "compact", true);

            Assert.AreEqual("InvalidOperationException: trace-696 thrown\nsecond line", entry.Value<string>("message"));
            AssertTrace(entry.Value<string>("stackTrace"), "trace-696 thrown");
        }

        [Test]
        public void EntryWithoutTrace_ReturnsEmptyStackTrace([Values("compact", "json", "detailed")] string format)
        {
            Debug.LogFormat(LogType.Log, LogOption.NoStacktrace, null, "{0}", MultiLine);

            var entry = (JObject)ReadLatest("trace-696", format, true);

            Assert.AreEqual(MultiLine, entry.Value<string>("message"));
            Assert.AreEqual("", entry.Value<string>("stackTrace"));
        }

        [Test]
        public void FilterText_AlsoMatchesTheTrace([Values(true, false)] bool includeStackTrace)
        {
            Debug.Log(SingleLine);
            var entry = ReadLatest(ThisFile, "compact", includeStackTrace);
            Assert.AreEqual(SingleLine, entry.Value<string>("message"));
        }

        // The offset is missing, out of range or never set: fall back to recognising frames.
        [TestCase(null)]
        [TestCase(0)]
        [TestCase(-1)]
        [TestCase(9999)]
        public void UnusableOffset_FallsBackToRecognisingFrames(int? offset)
        {
            const string trace = "UnityEngine.Debug:Log (object)\nProbe:Run () (at Assets/Probe.cs:10)";
            AssertSplit("first\n\nsecond\n" + trace + "\n", offset, "first\n\nsecond", trace);
            AssertSplit("first\r\nsecond\r\n" + trace, offset, "first\r\nsecond", trace);
            AssertSplit("first\nsecond", offset, "first\nsecond", "");
            AssertSplit("only", offset, "only", "");
        }

        [Test]
        public void EmptyMessage_KeepsTheTraceOutOfTheMessage()
            => AssertSplit("\nProbe.Run() in Assets/Probe.cs:line 10\n", 0, "", "Probe.Run() in Assets/Probe.cs:line 10");

        private static void AssertSplit(string text, int? offset, string message, string stackTrace)
        {
            var arguments = new object[] { text, offset };
            var actual = typeof(ConsoleHandler).GetMethod("SplitStackTrace", StaticFlags).Invoke(null, arguments);
            Assert.AreEqual(message, arguments[0]);
            Assert.AreEqual(stackTrace, actual);
        }

        private static JToken ReadLatest(string filterText, string format, bool? includeStackTrace)
            => Read(filterText, format, includeStackTrace, null)["logs"].First();

        private static JObject Read(string filterText, string format, bool? includeStackTrace, string groupBy)
        {
            var parameters = new JObject { ["count"] = 1, ["filterText"] = filterText };
            if (format != null) parameters["format"] = format;
            if (includeStackTrace.HasValue) parameters["includeStackTrace"] = includeStackTrace.Value;
            if (groupBy != null) parameters["groupBy"] = groupBy;
            var result = JObject.FromObject(ConsoleHandler.ReadConsole(parameters));
            Assert.IsTrue(result.Value<bool>("success"), result.ToString());
            return result;
        }

        private static void AssertTrace(string stackTrace, string message)
        {
            StringAssert.Contains(ThisFile, stackTrace);
            StringAssert.DoesNotContain(message, stackTrace);
            Assert.AreEqual(stackTrace.Trim('\r', '\n'), stackTrace);
        }
    }
}
