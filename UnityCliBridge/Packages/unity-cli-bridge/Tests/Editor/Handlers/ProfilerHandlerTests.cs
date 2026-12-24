using System.Collections;
using Newtonsoft.Json.Linq;
using NUnit.Framework;
using UnityCliBridge.Handlers;
using UnityEngine.TestTools;

namespace UnityCliBridge.Tests
{
    [TestFixture]
    public class ProfilerHandlerTests
    {
        [TearDown]
        public void TearDown()
        {
            ProfilerHandler.Stop(new JObject());
        }

        private static JObject ToJObject(object result)
        {
            return result as JObject ?? JObject.FromObject(result);
        }

        [Test]
        public void Start_ShouldRejectInvalidMode()
        {
            var result = ToJObject(ProfilerHandler.Start(new JObject
            {
                ["mode"] = "invalid"
            }));

            Assert.AreEqual("E_INVALID_MODE", result.Value<string>("code"));
            Assert.IsNotNull(result.Value<string>("error"));
        }

        [Test]
        public void Metrics_ShouldListAvailableAndRequireMetricNamesForCurrentValues()
        {
            var list = ToJObject(ProfilerHandler.GetAvailableMetrics(new JObject
            {
                ["listAvailable"] = true
            }));

            Assert.IsNull(list["error"]?.Value<string>());
            Assert.IsNotNull(list["categories"]?["Memory"]);
            Assert.IsNotNull(list["categories"]?["Rendering"]);

            var missing = ToJObject(ProfilerHandler.GetAvailableMetrics(new JObject()));

            Assert.AreEqual("E_INVALID_PARAMETER", missing.Value<string>("code"));
            StringAssert.Contains("No metrics specified", missing.Value<string>("error"));
        }

        [Test]
        public void Metrics_ExplainsUnrecordedAndUnsampledCounters()
        {
            ProfilerHandler.Start(new JObject
            {
                ["recordToFile"] = false,
                ["metrics"] = new JArray("Main Thread")
            });
            var result = ToJObject(ProfilerHandler.GetAvailableMetrics(new JObject
            {
                ["metrics"] = new JArray("Main Thread", "Total Used Memory")
            }));
            Assert.AreEqual(0, ((JArray)result["metrics"]).Count);
            var unavailable = (JArray)result["unavailable"];
            Assert.IsNotNull(unavailable, result.ToString());
            Assert.AreEqual("no_samples", (string)unavailable[0]["reason"]);
            Assert.AreEqual(0, (int)unavailable[0]["sampleCount"]);
            Assert.AreEqual("Total Used Memory", (string)unavailable[1]["name"]);
            Assert.AreEqual("not_recorded", (string)unavailable[1]["reason"]);
        }

        [UnityTest]
        public IEnumerator Metrics_ReadsSessionRepeatedlyWithoutConsumingStopSamples()
        {
            var start = ToJObject(ProfilerHandler.Start(new JObject
            {
                ["recordToFile"] = false,
                ["metrics"] = new JArray("Main Thread", "Total Used Memory")
            }));
            Assert.IsTrue(start.Value<bool>("isRecording"), start.ToString());
            yield return null;
            yield return null;

            var query = new JObject { ["metrics"] = new JArray("Main Thread", "Draw Calls Count") };
            var first = ToJObject(ProfilerHandler.GetAvailableMetrics(query));
            var second = ToJObject(ProfilerHandler.GetAvailableMetrics(new JObject()));
            var status = ToJObject(ProfilerHandler.GetStatus(new JObject()));
            var stop = ToJObject(ProfilerHandler.Stop(new JObject { ["sessionId"] = start["sessionId"] }));

            Assert.AreEqual(start["sessionId"], status["sessionId"]);
            Assert.IsTrue(status.Value<bool>("isRecording"));
            Assert.AreEqual(1, ((JArray)first["metrics"]).Count, first.ToString());
            Assert.AreEqual("Main Thread", (string)first["metrics"][0]["name"]);
            Assert.AreEqual("nanoseconds", (string)first["metrics"][0]["unit"]);
            Assert.Greater((int)first["metrics"][0]["sampleCount"], 0);
            Assert.AreEqual("not_recorded", (string)first["unavailable"][0]["reason"]);
            Assert.AreEqual(first["metrics"][0], second["metrics"][0]);
            Assert.AreEqual(second["metrics"], stop["metrics"]);
        }

        [Test]
        public void StartStatusStop_ShouldManageSingleSession()
        {
            var start = ToJObject(ProfilerHandler.Start(new JObject
            {
                ["recordToFile"] = false,
                ["maxDurationSec"] = 30
            }));

            Assert.IsNull(start["error"]?.Value<string>());
            Assert.IsTrue(start.Value<bool>("isRecording"));
            var sessionId = start.Value<string>("sessionId");
            Assert.IsNotEmpty(sessionId);

            var duplicate = ToJObject(ProfilerHandler.Start(new JObject
            {
                ["recordToFile"] = false
            }));
            Assert.AreEqual("E_ALREADY_RUNNING", duplicate.Value<string>("code"));
            Assert.AreEqual(sessionId, duplicate.Value<string>("sessionId"));

            var status = ToJObject(ProfilerHandler.GetStatus(new JObject()));
            Assert.IsTrue(status.Value<bool>("isRecording"));
            Assert.AreEqual(sessionId, status.Value<string>("sessionId"));
            Assert.IsNotNull(status["remainingSec"]);

            var stop = ToJObject(ProfilerHandler.Stop(new JObject
            {
                ["sessionId"] = sessionId
            }));
            Assert.IsNull(stop["error"]?.Value<string>());
            Assert.AreEqual(sessionId, stop.Value<string>("sessionId"));
            Assert.IsNull(stop["outputPath"]?.Type == JTokenType.Null ? null : stop["outputPath"]);
            Assert.GreaterOrEqual(stop.Value<double>("duration"), 0);

            var idle = ToJObject(ProfilerHandler.GetStatus(new JObject()));
            Assert.IsFalse(idle.Value<bool>("isRecording"));
        }
    }
}
