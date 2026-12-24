using System;
using System.Collections.Generic;
using System.Linq;
using NUnit.Framework;
using UnityCliBridge.RuntimeBridge;
using UnityEngine;

namespace UnityCliBridge.Tests.RuntimeBridge
{
    public class AgentRunTests
    {
        private sealed class World : IAgentScenario<int>
        {
            internal readonly List<int> Seeds = new List<int>();
            internal readonly List<Vector2> Inputs = new List<Vector2>();
            internal int Steps;
            public void Restore(int seed) { Seeds.Add(seed); Steps = 0; }
            public int ObservePlayer() => Steps;
            public int ObserveFull() => Steps + 100;
            public AgentOutcome Advance(IReadOnlyList<Vector2> inputs)
            {
                Inputs.AddRange(inputs);
                return ++Steps == 7 ? AgentOutcome.Success : AgentOutcome.Running;
            }
        }

        [Test]
        public void PairedTrialsRespectDelayCadenceScopeAndInputLimits()
        {
            var world = new World();
            var seen = new List<int>();
            var run = new AgentRun<int>(world, () => observation =>
            {
                seen.Add(observation);
                return new[] { new Vector2(.31f, 1.5f), Vector2.zero };
            }, new AgentSettings("Batch", "player", 2, 3, 4, 0, 1), new[] { 0, 2 }, 2, 42, 10);

            for (int i = 0; i < 28; i++) run.Tick(100 + i);
            Assert.IsFalse(run.Running);
            CollectionAssert.AreEqual(new[] { 42, 43, 42, 43 }, world.Seeds);
            CollectionAssert.AreEqual(Enumerable.Repeat(new[] { 0, 2, 4, 6 }, 4).SelectMany(x => x), seen);
            Assert.IsTrue(world.Inputs.All(p => p == new Vector2(.25f, 1)));
            var trace = run.Trace(2);
            Assert.AreEqual("Batch", (string)trace["mode"]);
            Assert.AreEqual(6, (int)trace["stats"]["count"]);
            Assert.AreEqual(7, (int)trace["total"]);
            Assert.AreEqual(0, (int)trace["frames"][1]["values"]["inputCount"]);
            Assert.AreEqual(1, (int)trace["frames"][2]["values"]["inputCount"]);
            Assert.AreEqual(114, (int)trace["frames"][2]["values"]["sourceFrame"]);
            Assert.AreEqual(0, (int)trace["frames"][4]["values"]["inputCount"]);
            Assert.AreEqual(1, (int)trace["frames"][5]["values"]["inputCount"]);
            Assert.AreEqual(1, (double)run.Results()["rates"][1]["successRate"]);
        }

        [Test]
        public void StopKeepsPartialEvidenceOutOfRateAndTimeoutFails()
        {
            var world = new World();
            var run = new AgentRun<int>(world, () => n =>
            {
                Assert.GreaterOrEqual(n, 100);
                return Array.Empty<Vector2>();
            }, new AgentSettings("Realtime Agent", "full"), new[] { 0 }, 2, 7, 3);
            for (int i = 0; i < 4; i++) run.Tick(i);
            run.Stop();
            run.Tick(4);
            var report = run.Results();
            Assert.AreEqual("full", (string)report["constraints"]["scope"]);
            Assert.AreEqual("timeout", (string)report["trials"][0]["outcome"]);
            Assert.AreEqual("stopped", (string)report["trials"][1]["outcome"]);
            Assert.AreEqual(1, (int)report["rates"][0]["completed"]);
            Assert.AreEqual(0, (double)report["rates"][0]["successRate"]);
            Assert.AreEqual(1, (int)run.Trace(1)["total"]);
        }

        [Test]
        public void PairedNoiseAndPolicyResetSurvivePagingAndDuplicateTicks()
        {
            var world = new World();
            var run = new AgentRun<int>(world, () =>
            {
                int index = 0;
                return _ => new[] { new Vector2(.3f + .05f * index++, .5f) };
            }, new AgentSettings("Batch", "player", error: .1f), new[] { 0, 1 }, 1, 12, 7);
            for (int i = 0; i < 14; i++)
            {
                run.Tick(i);
                run.Tick(i);
            }
            Assert.AreEqual(13, world.Inputs.Count);
            Assert.AreNotEqual(.5f, world.Inputs[0].y);
            CollectionAssert.AreEqual(world.Inputs.Take(6), world.Inputs.Skip(7));
            var page = run.Trace(1, 1, 2);
            Assert.AreEqual(3, (int)page["nextOffset"]);
            Assert.AreEqual(8, (int)page["frames"][0]["frame"]);
            Assert.AreEqual(1, (int)page["delayFrames"]);
            Assert.IsTrue((bool)page["constraints"]["forbidFuture"]);
        }

        [Test]
        public void PolicyErrorTerminatesRunAndPreservesPriorFrames()
        {
            var run = new AgentRun<int>(new World(), () => step =>
            {
                if (step == 1) throw new InvalidOperationException("policy failed");
                return Array.Empty<Vector2>();
            }, new AgentSettings("Batch", "player"), new[] { 0 }, 2, 12, 7);
            run.Tick(0);
            Assert.Throws<InvalidOperationException>(() => run.Tick(1));
            Assert.IsFalse(run.Running);
            Assert.AreEqual("policy failed", run.Error);
            Assert.AreEqual("error", (string)run.Trace(0)["outcome"]);
            Assert.AreEqual(1, (int)run.Trace(0)["total"]);
            Assert.AreEqual(0, (int)run.Results()["rates"][0]["completed"]);
        }

        [Test]
        public void RejectsFutureAccessInvalidConstraintsAndExcessiveStorage()
        {
            Assert.Throws<ArgumentException>(() => new AgentSettings("Batch", "player", forbidFuture: false));
            Assert.Throws<ArgumentException>(() => new AgentSettings("Batch", "other"));
            Assert.Throws<ArgumentException>(() => new AgentSettings("Batch", "full", inputEvery: 0));
            Assert.Throws<ArgumentException>(() => new AgentRun<int>(new World(), () => _ => Array.Empty<Vector2>(),
                new AgentSettings("Batch", "player"), new[] { 1 }, 1000, 0, 10000));
        }
    }
}
