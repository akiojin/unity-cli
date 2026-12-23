using System;
using System.Linq;
using Newtonsoft.Json.Linq;
using NUnit.Framework;
using UnityCliBridge.RuntimeBridge;
using UnityEngine;

namespace UnityCliBridge.Tests.RuntimeBridge
{
    public class ReplayRunTests
    {
        private const float Step = .02f;

        private sealed class World : IReplayScenario
        {
            internal float Live = .1f, Position, LastDelta;
            internal int Frame, Reads, Restores, PerturbAt = -1;
            private System.Random random;
            public string[] InputNames => new[] { "move" };
            public bool SeedManaged => true;
            public bool WallClockIndependent => true;
            public void Restore(int seed) { random = new System.Random(seed); Position = 0; Frame = 0; Restores++; }
            public void ReadInput(float[] input) { Reads++; input[0] = Live + Frame * .1f; }
            public void Advance(float[] input, float deltaTime)
            {
                Frame++;
                LastDelta = deltaTime;
                Position += input[0] * deltaTime + (float)random.NextDouble();
                if (Frame == PerturbAt) Position += .001f;
                input[0] = 99; // The runner must not store or replay adapter mutations.
            }
            public void HashState(ref StateHash hash) { hash.Add(Frame); hash.Add(Position); }
        }

        private static void Finish(ReplayRun run)
        {
            for (int i = 0; run.Running && i < 100; i++) run.Tick(i, i * 20.001);
            Assert.IsFalse(run.Running);
        }

        private static ReplayRecording Recorded(World world, int seed = 7, int frames = 5)
        {
            var run = ReplayRun.Record(world, seed, frames, Step);
            Finish(run);
            return run.Recording;
        }

        [Test]
        public void SameSeedReplaysMatchTwiceWithoutReadingLiveInput()
        {
            var world = new World();
            var recording = Recorded(world);
            world.Live = 50;
            for (int i = 0; i < 2; i++)
            {
                var run = ReplayRun.Replay(world, ReplayRecording.FromJson(JObject.Parse(recording.ToJson().ToString())));
                Finish(run);
                var result = run.Results();
                Assert.AreEqual("match", (string)result["comparison"]["verdict"]);
                Assert.AreEqual(5, (int)result["comparison"]["comparedFrames"]);
                Assert.AreEqual("Replay", (string)result["mode"]);
                Assert.IsTrue((bool)result["equalSpeedEvidence"]);
            }
            Assert.AreEqual(5, world.Reads);
            Assert.AreEqual(Step, world.LastDelta);
        }

        [Test]
        public void ReportsFirstDivergentLogicalFrameAndKind()
        {
            var world = new World();
            var recording = Recorded(world);
            world.PerturbAt = 3;
            var run = ReplayRun.Replay(world, recording);
            Finish(run);
            var difference = run.Results()["comparison"];
            Assert.AreEqual("diverged", (string)difference["verdict"]);
            Assert.AreEqual(3, (int)difference["firstDivergence"]["frame"]);
            Assert.AreEqual("state", (string)difference["firstDivergence"]["kind"]);
            Assert.AreNotEqual((string)difference["firstDivergence"]["expectedHash"],
                (string)difference["firstDivergence"]["actualHash"]);

            world.PerturbAt = -1;
            world.Live = .2f;
            Assert.AreEqual("input", (string)ReplayRecording.Compare(recording, Recorded(world))["firstDivergence"]["kind"]);
            world.Live = .1f;
            var length = ReplayRecording.Compare(recording, Recorded(world, frames: 4))["firstDivergence"];
            Assert.AreEqual("length", (string)length["kind"]);
            Assert.AreEqual(5, (int)length["frame"]);
            Assert.AreEqual(1, (int)ReplayRecording.Compare(recording, Recorded(world, 8))["firstDivergence"]["frame"]);
        }

        [Test]
        public void StoppedReplayIsIncompleteEvenWhenItsPrefixMatches()
        {
            var world = new World();
            var run = ReplayRun.Replay(world, Recorded(world));
            run.Tick(0, 0);
            run.Tick(1, 20.001);
            run.Stop();
            var result = run.Results();
            Assert.AreEqual("incomplete", (string)result["comparison"]["verdict"]);
            Assert.AreEqual(2, (int)result["comparison"]["comparedFrames"]);
            Assert.IsFalse((bool)result["equalSpeedEvidence"]);
        }

        [Test]
        public void RealTimePacingSkipsEarlyFramesCatchesUpAndFlagsTheLimit()
        {
            var world = new World();
            var run = ReplayRun.Record(world, 1, 60, Step);
            run.Tick(0, 1000);
            run.Tick(1, 1005);
            Assert.AreEqual(1, run.Frame);
            run.Tick(2, 1060.001);
            Assert.AreEqual(4, run.Frame);
            run.Tick(3, 1900);
            Assert.AreEqual(12, run.Frame);
            for (int i = 4; run.Running; i++) run.Tick(i, 2200 + i);
            Assert.AreEqual(8, (int)run.Results()["pace"]["maxCatchUp"]);
            Assert.IsFalse((bool)run.Results()["equalSpeedEvidence"]);
        }

        [Test]
        public void ChangedTimeScaleIsNotEqualSpeedEvidence()
        {
            float before = Time.timeScale;
            try
            {
                var run = ReplayRun.Record(new World(), 1, 3, Step);
                Time.timeScale = 2;
                run.Tick(0, 0);
                Time.timeScale = 1;
                run.Tick(1, 20.001);
                run.Tick(2, 40.002);
                Assert.AreEqual("completed", (string)run.Results()["outcome"]);
                Assert.IsFalse((bool)run.Results()["equalSpeedEvidence"]);
            }
            finally { Time.timeScale = before; }
        }

        [Test]
        public void StepAdvancesOnlyRequestedFramesAndNeverClaimsEqualSpeed()
        {
            var world = new World();
            var run = ReplayRun.StepMode(world, 7, 5, Step);
            int now = Time.frameCount;
            var paused = (string)run.Results()["stateHash"];
            for (int i = 1; i < 5; i++) run.Tick(now + i, i * 1000);
            Assert.AreEqual(0, run.Frame);
            Assert.AreEqual(paused, (string)run.Results()["stateHash"]);

            run.Step(1);
            run.Tick(now, 0); // The request's own render frame must not advance.
            Assert.AreEqual(0, run.Frame);
            run.Tick(now + 10, 0);
            run.Tick(now + 10, 0);
            run.Tick(now + 11, 0);
            Assert.AreEqual(1, run.Frame);

            run.Step(4);
            Assert.Throws<InvalidOperationException>(() => run.Step(1));
            for (int i = 12; i < 16; i++) run.Tick(now + i, 0);
            var result = run.Results();
            Assert.AreEqual("Step", (string)result["mode"]);
            Assert.AreEqual("completed", (string)result["outcome"]);
            Assert.IsFalse((bool)result["equalSpeedEvidence"]);
            CollectionAssert.AreEqual(new[] { 1, 2, 3, 4, 5 }, run.Frames()["frames"].Select(f => (int)f["frame"]));

            var replay = ReplayRun.Replay(world, run.Recording);
            Finish(replay);
            Assert.AreEqual("match", (string)replay.Results()["comparison"]["verdict"]);
            Assert.AreEqual("Step", (string)replay.Results()["comparison"]["baselineMode"]);
        }

        [Test]
        public void StepRejectsWallClockGesturesAndOffsetsOutsideTheRequest()
        {
            var run = ReplayRun.StepMode(new World(), 7, 5, Step);
            foreach (var step in new[]
            {
                "{type:'keyboard',frameOffset:0,params:{action:'press',key:'J',holdSeconds:0.1}}",
                "{type:'touch',frameOffset:0,params:{action:'swipe',endX:80}}",
                "{type:'keyboard',frameOffset:1,params:{action:'press',key:'J'}}"
            })
                Assert.Throws<ArgumentException>(() => run.Step(1, new JArray(JObject.Parse(step))));
            Assert.Throws<ArgumentException>(() => run.Step(6));
            Assert.AreEqual(0, (int)run.Results()["pendingFrames"]);
            Assert.Throws<InvalidOperationException>(() => ReplayRun.Record(new World(), 1, 3, Step).Step(1));
        }

        [Test]
        public void RejectsRecordingFromAnotherBuildBeforeTouchingState()
        {
            var world = new World();
            var json = Recorded(world).ToJson();
            int restores = world.Restores;
            json["conditions"]["buildGuid"] = "another";
            Assert.Throws<InvalidOperationException>(() => ReplayRun.Replay(world, ReplayRecording.FromJson(json)));
            Assert.AreEqual(restores, world.Restores);
            json["inputs"].Last.Remove();
            Assert.Throws<ArgumentException>(() => ReplayRecording.FromJson(json));
        }

        [Test]
        public void RecordsConditionsAndMarksGameClaimsAsDeclared()
        {
            var conditions = Recorded(new World()).ToJson()["conditions"];
            Assert.AreEqual(20, (double)conditions["fixedStepMs"], 1e-4);
            Assert.AreEqual(Application.platform.ToString(), (string)conditions["platform"]);
            Assert.AreEqual(Application.unityVersion, (string)conditions["unityVersion"]);
            Assert.IsTrue((bool)conditions["declaredByGame"]["seedManaged"]);
            Assert.IsTrue((bool)conditions["declaredByGame"]["wallClockIndependent"]);
            Assert.Throws<ArgumentException>(() => ReplayRun.Record(new World(), 1, 36001, Step));
            Assert.Throws<ArgumentException>(() => ReplayRun.Record(new World(), 1, 1, 0));
        }

        [Test]
        public void AdapterErrorEndsTheRun()
        {
            var world = new World { Live = float.NaN };
            var run = ReplayRun.Record(world, 1, 3, Step);
            Assert.Throws<ArgumentException>(() => run.Tick(0, 0));
            Assert.AreEqual("error", (string)run.Results()["outcome"]);
            Assert.IsNotNull(run.Error);
        }
    }
}
