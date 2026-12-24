#if UNITY_EDITOR && ENABLE_INPUT_SYSTEM && UNITY_INPUT_SYSTEM_PACKAGE
using System;
using System.Collections;
using System.Linq;
using Newtonsoft.Json.Linq;
using NUnit.Framework;
using UnityEngine;
using UnityEngine.InputSystem;
using UnityEngine.TestTools;

namespace UnityCliBridge.Tests.PlayMode
{
    public class FrameInputTests
    {
        private InputSettings.UpdateMode previous;

        [SetUp]
        public void Setup()
        {
            previous = InputSystem.settings.updateMode;
            InputSystem.settings.updateMode = InputSettings.UpdateMode.ProcessEventsInDynamicUpdate;
        }

        [TearDown]
        public void Cleanup()
        {
            FrameInput.Reset();
            InputSystem.settings.updateMode = previous;
        }

        private static JObject Key(int offset, string key, string action = "press") => new JObject
        {
            ["type"] = "keyboard", ["frameOffset"] = offset,
            ["params"] = new JObject { ["action"] = action, ["key"] = key }
        };

        private static JObject Submit(params JObject[] steps) =>
            FrameInput.Execute("create_input_sequence", new JObject { ["sequence"] = new JArray(steps) });

        private static JObject Query(JObject receipt, string operation = "status") =>
            FrameInput.Execute("create_input_sequence", new JObject
            {
                ["sequenceId"] = receipt["sequenceId"], ["operation"] = operation
            });

        [UnityTest]
        public IEnumerator DynamicOffsetsExposeDistinctPressedAndReleasedFrames()
        {
            var job = Submit(Key(0, "J"), Key(1, "J", "release"), Key(2, "J"));
            Assert.AreEqual("accepted", (string)job["status"]);
            for (int i = 0; i < 3; ++i)
            {
                yield return null;
                var change = Query(job)["changes"][i];
                Assert.AreEqual(Time.frameCount, (int)change["appliedFrame"]);
                Assert.AreEqual(Time.frameCount, (int)change["requestedFrame"]);
                Assert.AreEqual(i != 1, Keyboard.current.jKey.isPressed);
                Assert.AreEqual(JTokenType.Null, change["consumedFrame"].Type);
            }
            Assert.AreEqual("completed", (string)Query(job)["status"]);
        }

        [UnityTest]
        public IEnumerator CancellationReleasesOnlyControlsStillOwnedByTheJob()
        {
            var real = Keyboard.current;
            bool? before = real?.jKey.isPressed;
            var first = Submit(Key(0, "J"), Key(0, "K"), Key(60, "J", "release"));
            yield return null;
            var second = Submit(Key(0, "K"));
            yield return null;
            var cancel = Query(first, "cancel");
            Assert.AreEqual(1, (int)cancel["unexecuted"]);
            Assert.IsTrue(Keyboard.current.jKey.isPressed);
            yield return null;
            Assert.IsFalse(Keyboard.current.jKey.isPressed);
            Assert.IsTrue(Keyboard.current.kKey.isPressed);
            Assert.AreEqual(before, real?.jKey.isPressed);
            var release = Query(first)["changes"].Last;
            Assert.AreEqual("cancelRelease", (string)release["reason"]);
            Assert.AreEqual(Time.frameCount, (int)release["appliedFrame"]);
            Assert.AreEqual("completed", (string)Query(second)["status"]);
            Query(first, "cancel");
            yield return null;
            Assert.AreEqual(3, Query(first)["changes"].Count());
        }

        [UnityTest]
        public IEnumerator DelayedUpdateReportsDriftAndDoesNotCollapseOffsets()
        {
            var job = Submit(Key(0, "J"), Key(1, "J", "release"), Key(2, "J"));
            yield return null;
            var origin = Time.frameCount;
            InputSystem.settings.updateMode = InputSettings.UpdateMode.ProcessEventsManually;
            yield return null;
            yield return null;
            InputSystem.settings.updateMode = InputSettings.UpdateMode.ProcessEventsInDynamicUpdate;
            yield return null;
            var delayed = Query(job)["changes"][1];
            Assert.AreEqual(origin + 1, (int)delayed["requestedFrame"]);
            Assert.AreEqual(Time.frameCount, (int)delayed["appliedFrame"]);
            Assert.IsTrue((bool)delayed["late"]);
            Assert.IsFalse(Keyboard.current.jKey.isPressed);
            yield return null;
            Assert.IsTrue(Keyboard.current.jKey.isPressed);
        }

        [UnityTest]
        public IEnumerator FourDevicesReachGamePollingAndTouchEndsOnCancel()
        {
            var job = Submit(Key(0, "J"),
                JObject.Parse("{type:'mouse',frameOffset:0,params:{action:'button',button:'left'}}"),
                JObject.Parse("{type:'gamepad',frameOffset:0,params:{action:'button',button:'A'}}"),
                JObject.Parse("{type:'touch',frameOffset:0,params:{action:'swipe',duration:1000,endX:80}}"));
            yield return null;
            Assert.AreEqual("completed", (string)Query(job)["status"]);
            Assert.IsTrue(Keyboard.current.jKey.isPressed);
            Assert.IsTrue(Mouse.current.leftButton.isPressed);
            Assert.IsTrue(Gamepad.current.buttonSouth.isPressed);
            Assert.IsTrue(Touchscreen.current.primaryTouch.press.isPressed);
            Query(job, "cancel");
            yield return null;
            Assert.IsFalse(Touchscreen.current.primaryTouch.press.isPressed);
            Assert.IsFalse(Mouse.current.leftButton.isPressed);
            Assert.IsFalse(Gamepad.current.buttonSouth.isPressed);
            Assert.AreEqual(4, Query(job)["changes"].Count(c => (string)c["reason"] == "cancelRelease"));
        }

        [UnityTest]
        public IEnumerator ReadyWaitsForDueInputAndDetectsSkippedGameFrames()
        {
            var id = (string)Submit(Key(0, "J"), Key(2, "J", "release"))["sequenceId"];
            Assert.IsFalse(FrameInput.Ready(id, 0));
            yield return null;
            Assert.IsTrue(FrameInput.Ready(id, 0));
            Assert.IsTrue(FrameInput.Ready(id, 1));
            Assert.IsFalse(FrameInput.Ready(id, 2));
            yield return null;
            yield return null;
            Assert.IsTrue(FrameInput.Ready(id, 2));
            Assert.Throws<InvalidOperationException>(() => FrameInput.Ready(id, 1));
        }

        [Test]
        public void RejectUnsupportedClocksAndInvalidStepsBeforeInjection()
        {
            var before = InputSystem.devices.Count;
            Assert.Throws<ArgumentException>(() => Submit(Key(0, "J"), Key(-1, "J")));
            Assert.Throws<ArgumentException>(() => Submit(Key(0, "invalid")));
            Assert.Throws<InvalidOperationException>(() => FrameInput.Execute("create_input_sequence",
                new JObject { ["clock"] = "game", ["sequence"] = new JArray(Key(0, "K")) }));
            InputSystem.settings.updateMode = InputSettings.UpdateMode.ProcessEventsInFixedUpdate;
            Assert.Throws<InvalidOperationException>(() => Submit(Key(0, "J")));
            Assert.AreEqual(before, InputSystem.devices.Count);
        }
    }
}
#endif
