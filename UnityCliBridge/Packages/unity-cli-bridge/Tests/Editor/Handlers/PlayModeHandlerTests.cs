using Newtonsoft.Json.Linq;
using NUnit.Framework;
using UnityCliBridge.Handlers;

namespace UnityCliBridge.Tests
{
    [TestFixture]
    public class PlayModeHandlerTests
    {
        [Test]
        public void EditorStateExposesCompilationErrorCount()
        {
            var state = PlayModeHandler.HandleCommand("get_editor_state", new JObject());
            Assert.IsNotNull(state.SelectToken("state.playability.compilation.errorCount"));
        }

        [Test]
        public void GetEditorState_ShouldReturnPlayModeDiagnostics()
        {
            var result = PlayModeHandler.HandleCommand("get_editor_state", new JObject());

            Assert.AreEqual("success", result.Value<string>("status"));
            Assert.IsNotNull(result["state"]?["isPlaying"]);
            Assert.IsNotNull(result["state"]?["isPaused"]);
            Assert.IsNotNull(result["state"]?["playability"]?["reason"]);
        }

        [Test]
        public void StopCancelsRepeatedDelayedPlay()
        {
            var options = new JObject { ["delayMs"] = 60000 };
            try
            {
                PlayModeHandler.HandleCommand("play_game", options);
                var queued = PlayModeHandler.HandleCommand("play_game", options);
                Assert.IsTrue(queued.SelectToken("state.playability.playRequested").Value<bool>());
            }
            finally
            {
                PlayModeHandler.HandleCommand("stop_game", new JObject());
            }
            var state = PlayModeHandler.HandleCommand("get_editor_state", new JObject());
            Assert.IsFalse(state.SelectToken("state.playability.playRequested").Value<bool>());
        }

        [Test]
        public void PauseGame_ShouldReturnErrorWhenNotPlaying()
        {
            var result = PlayModeHandler.HandleCommand("pause_game", new JObject());

            Assert.AreEqual("error", result.Value<string>("status"));
            StringAssert.Contains("Not in play mode", result.Value<string>("error"));
        }

        [Test]
        public void StepGame_RequiresPausedPlayModeAndBoundedFrames()
        {
            var result = PlayModeHandler.HandleCommand("step_game", new JObject());
            Assert.AreEqual("error", result.Value<string>("status"));
            StringAssert.Contains("Not in play mode", result.Value<string>("error"));
            foreach (var frames in new JToken[] { 0, 1001, 1.5, "2" })
            {
                result = PlayModeHandler.HandleCommand("step_game", new JObject { ["frames"] = frames });
                StringAssert.Contains("frames must be", result.Value<string>("error"));
            }
        }
    }
}
