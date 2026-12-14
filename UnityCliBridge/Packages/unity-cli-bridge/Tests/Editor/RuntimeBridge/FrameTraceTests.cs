using System;
using System.Linq;
using Newtonsoft.Json.Linq;
using NUnit.Framework;
using UnityCliBridge.RuntimeBridge;

namespace UnityCliBridge.Tests.RuntimeBridge
{
    public class FrameTraceTests
    {
        private static JObject Call(string tool, string args = "{}")
        {
            return JObject.Parse(RuntimeCommandRouter.Handle(new RuntimeCommand
            {
                Id = "trace-test", Type = tool, Parameters = JObject.Parse(args)
            }, null));
        }

        [Test]
        public void TraceToolsAreListedAndValidateArguments()
        {
            foreach (var name in new[] { "start_frame_trace", "stop_frame_trace", "get_frame_trace" })
                CollectionAssert.Contains(RuntimeToolRegistry.BuiltinNames, name);
            Assert.AreEqual("INVALID_ARGUMENT", (string)Call("start_frame_trace", "{mode:'Replay',capacity:0}")["code"]);
            Assert.AreEqual("INVALID_ARGUMENT", (string)Call("start_frame_trace", "{mode:'Typo'}")["code"]);
            Assert.IsTrue((bool)Call("start_frame_trace", "{mode:'Replay'}")["success"]);
            try
            {
                Assert.IsFalse((bool)Call("get_frame_trace")["success"]);
                Assert.IsFalse((bool)Call("start_frame_trace", "{mode:'Replay'}")["success"]);
            }
            finally { Call("stop_frame_trace"); }
            Assert.IsTrue((bool)Call("get_frame_trace")["success"]);
        }

        [Test]
        public void PercentilesUseElapsedTimeAndOnlyTheRequestedRange()
        {
            var trace = new TraceBuffer(102, 95, "Replay", Array.Empty<string>());
            double ms = 0;
            for (int i = 0; i <= 101; ++i)
                trace.Sample(i, ms += i, .01f, i / 50, 1);
            var result = trace.Read(1, 100, 0, 5);
            var stats = result["stats"];
            Assert.AreEqual(50, (double)stats["p50"]);
            Assert.AreEqual(95, (double)stats["p95"]);
            Assert.AreEqual(99, (double)stats["p99"]);
            Assert.AreEqual(100, (double)stats["max"]);
            Assert.AreEqual(5, (int)stats["hitches"]);
            Assert.AreEqual(.05, (double)stats["overBudgetRate"]);
            Assert.AreEqual(5, (int)stats["longestRun"]);
            Assert.AreEqual(2, (int)stats["gc"]);
            Assert.AreEqual(5, result["frames"].Count());
            Assert.AreEqual(5, (int)result["nextOffset"]);
        }

        [Test]
        public void WrapGapsAndInputsAreAuditable()
        {
            var trace = new TraceBuffer(3, 10, "Replay", new[] { "hp" });
            trace.Sample(1, 10, .01f, 0, 0);
            trace.FixedTick();
            trace.FixedTick();
            trace.Mark(7, InputStage.Injected, 2, 15);
            trace.Sample(2, 30, .01f, 0, 1);
            trace.Mark(7, InputStage.Applied, 3, 35);
            trace.Values[0] = 42;
            trace.Sample(3, 50, .01f, 0, 2);
            trace.Sample(5, 90, .01f, 0, 3);
            var result = trace.Read(0, 5, 0, 10);
            Assert.AreEqual(1, (int)result["overwritten"]);
            Assert.AreEqual(1, (int)result["missing"]);
            Assert.AreEqual(2, (int)result["stats"]["count"]);
            var row = result["frames"][1];
            Assert.AreEqual(42, (double)row["values"]["hp"]);
            Assert.AreEqual(2, (int)row["fixedTick"]);
            Assert.AreEqual(JTokenType.Null, row["gameTick"].Type);
            var input = result["inputs"][0];
            Assert.AreEqual(7, (int)input["id"]);
            Assert.AreEqual(3, (int)input["applied"]["frame"]);
            Assert.AreEqual(20, (double)input["injectionToApplication"]["ms"]);
            Assert.AreEqual(1, (int)input["injectionToApplication"]["frames"]);
            Assert.AreEqual(JTokenType.Null, input["consumed"].Type);
        }

        [Test]
        public void MarkerOverflowAndMissingIntervalsAreExplicit()
        {
            var trace = new TraceBuffer(1, 10, "Step", Array.Empty<string>());
            for (int i = 0; i < 65; ++i) trace.Mark(i, InputStage.Applied, 5, 10);
            trace.GameTick(0);
            trace.Sample(5, 10, 0, 0, 1);
            trace.AddCapture(5, 4);
            var result = trace.Read(5, 5, 0, 1);
            Assert.AreEqual(1, (int)result["droppedInputMarkers"]);
            Assert.AreEqual(64, result["inputs"].Count());
            Assert.AreEqual(0, (int)result["frames"][0]["gameTick"]);
            Assert.AreEqual(5, (double)result["frames"][0]["bridgeMs"]);
            Assert.IsTrue((bool)result["capture"]);
            Assert.AreEqual(JTokenType.Null, result["stats"]["p99"].Type);
            Assert.AreEqual(JTokenType.Null, result["stats"]["overBudgetRate"].Type);
        }

        [Test]
        public void HooksPreserveSimultaneousChangesAndLatenciesAcrossPages()
        {
            var trace = new TraceBuffer(4, 10, "Replay", Array.Empty<string>());
            trace.Mark(1, InputStage.Injected, 1, 11);
            trace.Sample(1, 12, 0, 0, 0);
            trace.Mark(1, InputStage.Applied, 2, 21);
            trace.Mark(2, InputStage.Applied, 2, 22);
            trace.Mark(1, InputStage.Consumed, 2, 23);
            trace.Sample(2, 24, 0, 0, 0);
            trace.Mark(1, InputStage.Reacted, 3, 31);
            trace.Sample(3, 32, 0, 0, 0);
            var inputs = trace.Read(1, 3, 1, 1)["inputs"];
            Assert.AreEqual(2, inputs.Count());
            var input = inputs.Single(x => (long)x["id"] == 1);
            Assert.AreEqual(2, (double)input["applicationToConsumption"]["ms"]);
            Assert.AreEqual(1, (int)input["consumptionToReaction"]["frames"]);
            Assert.AreEqual(20, (double)input["injectionToReaction"]["ms"]);
        }

        [Test]
        public void TenMinutesAtSixtyHzWithoutRecordingAllocations()
        {
            var trace = new TraceBuffer(36000, 17, "Replay", Array.Empty<string>());
            trace.Sample(0, 0, 0, 0, 0);
            trace.Mark(0, InputStage.Applied, 0, 0);
            var before = GC.GetAllocatedBytesForCurrentThread();
            for (int i = 1; i <= 36000; ++i)
            {
                trace.Mark(i, InputStage.Applied, i, i * 1000d / 60);
                trace.Sample(i, i * 1000d / 60, 1f / 60, 0, 0);
            }
            var allocated = GC.GetAllocatedBytesForCurrentThread() - before;
            Assert.AreEqual(0, allocated);
            var result = trace.Read(1, 36000, 35999, 1);
            Assert.AreEqual(36000, (int)result["stats"]["count"]);
            Assert.AreEqual(36000, (int)result["frames"][0]["frame"]);
            Assert.AreEqual(0, (int)result["missing"]);
        }
    }
}
