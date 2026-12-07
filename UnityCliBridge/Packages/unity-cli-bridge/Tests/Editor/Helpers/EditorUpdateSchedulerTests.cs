using System;
using System.Collections;
using System.Text.RegularExpressions;
using NUnit.Framework;
using UnityCliBridge.Helpers;
using UnityEditor;
using UnityEngine;
using UnityEngine.TestTools;

namespace UnityCliBridge.Tests.Helpers
{
    // Issue #578: a background Editor does not pump EditorApplication.delayCall,
    // so deferred bridge work must ride on EditorApplication.update instead.
    public class EditorUpdateSchedulerTests
    {
        [UnityTest]
        public IEnumerator OnNextUpdate_RunsExactlyOnceWithoutDelayCall()
        {
            var delayCallBefore = EditorApplication.delayCall;
            var runs = 0;
            EditorUpdateScheduler.OnNextUpdate(() => runs++);
            Assert.AreEqual(delayCallBefore, EditorApplication.delayCall);
            Assert.AreEqual(0, runs, "The action must not run inside the scheduling call");
            for (var frame = 0; frame < 10 && runs == 0; frame++) yield return null;
            Assert.AreEqual(1, runs);
            yield return null;
            yield return null;
            Assert.AreEqual(1, runs);
        }

        [UnityTest]
        public IEnumerator OnNextUpdate_DoesNotRepeatAnActionThatThrows()
        {
            var runs = 0;
            LogAssert.Expect(LogType.Exception, new Regex("scheduler fixture failure"));
            EditorUpdateScheduler.OnNextUpdate(() =>
            {
                runs++;
                throw new InvalidOperationException("scheduler fixture failure");
            });
            for (var frame = 0; frame < 10 && runs == 0; frame++) yield return null;
            yield return null;
            yield return null;
            Assert.AreEqual(1, runs);
        }

        [Test]
        public void OnNextUpdate_RejectsNull()
        {
            Assert.Throws<ArgumentNullException>(() => EditorUpdateScheduler.OnNextUpdate(null));
        }

        [UnityTest]
        public IEnumerator DebouncedAssetRefresh_DoesNotDependOnDelayCall()
        {
            var delayCallBefore = EditorApplication.delayCall;
            DebouncedAssetRefresh.Request();
            DebouncedAssetRefresh.Request();
            Assert.AreEqual(delayCallBefore, EditorApplication.delayCall,
                "Background Editors must not depend on an inspector delayCall");
            // Let the coalesced refresh run so it does not leak into other tests.
            yield return null;
            yield return null;
        }
    }
}
