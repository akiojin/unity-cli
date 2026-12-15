using System;
using System.Linq;
using NUnit.Framework;
using UnityEditor;
using UnityEditor.Build;

namespace UnityCliBridge.Tests.Editor
{
    public class RuntimeBuildStampTests
    {
        [TestCase(BuildTarget.iOS)]
        [TestCase(BuildTarget.Android)]
        public void DevicesGenerateRotatingCredentials(BuildTarget target)
        {
            Assert.IsNull(RuntimeBuildStamp.CreateCredential(BuildTarget.StandaloneOSX));
            var first = RuntimeBuildStamp.CreateCredential(target);
            Assert.AreEqual(32, Convert.FromBase64String(first).Length);
            Assert.AreNotEqual(first, RuntimeBuildStamp.CreateCredential(target));
        }

        [Test]
        public void RuntimeBuildStamp_IsDiscoverableAndConstructible()
        {
            var callback = TypeCache.GetTypesDerivedFrom<IPreprocessBuildWithReport>()
                .SingleOrDefault(type => type.FullName == "UnityCliBridge.RuntimeBuildStamp" &&
                    type.Assembly.GetName().Name == "UnityCliBridge.Editor");

            Assert.That(callback, Is.Not.Null);
            Assert.That(Activator.CreateInstance(callback), Is.InstanceOf<IPostprocessBuildWithReport>());
            Assert.That(Activator.CreateInstance(callback), Is.InstanceOf<IUnityLinkerProcessor>());
        }

        [TestCase("UNITY_CLI_RUNTIME", BuildOptions.Development, true)]
        [TestCase("FOO; UNITY_CLI_RUNTIME ;BAR", BuildOptions.Development | BuildOptions.AllowDebugging, true)]
        [TestCase("UNITY_CLI_RUNTIME", BuildOptions.None, false)]
        [TestCase("UNITY_CLI_RUNTIME", BuildOptions.AllowDebugging, false)]
        [TestCase("", BuildOptions.Development, false)]
        [TestCase("UNITY_CLI_RUNTIME_X", BuildOptions.Development, false)]
        public void IncludesRuntime_RequiresDefineAndDevelopmentBuild(string defines, BuildOptions options, bool expected)
        {
            Assert.That(RuntimeBuildStamp.IncludesRuntime(defines, options), Is.EqualTo(expected));
        }

        [TestCase(BuildOptions.Development, "UNITY_CLI_RUNTIME", true)]
        [TestCase(BuildOptions.Development, "", false)]
        [TestCase(BuildOptions.None, "UNITY_CLI_RUNTIME", false)]
        [TestCase(BuildOptions.None, "", false)]
        public void PlayerDefinesAreScopedToOneBuild(BuildOptions options, string defines, bool expected)
        {
            const string marker = "UNITY_CLI_DEVELOPMENT_PLAYER";
            var previous = new[] { "GAME", marker };
            var actual = RuntimeBuildStamp.PlayerDefines(defines, options, previous);
            CollectionAssert.AreEqual(expected ? new[] { "GAME", marker } : new[] { "GAME" }, actual);
            CollectionAssert.AreEqual(new[] { "GAME", marker }, previous);
        }

        // Issue #581: a non-Development Player must not contain the runtime
        // bridge assembly, so its asmdef has to be constrained on the build kind.
        [Test]
        public void RuntimeBridgeAssembly_IsExcludedFromNonDevelopmentPlayers()
        {
            // Resolved through the package: the assembly itself is not compiled
            // in projects that do not define UNITY_CLI_RUNTIME.
            var package = UnityEditor.PackageManager.PackageInfo.FindForAssembly(typeof(RuntimeBuildStamp).Assembly);
            var path = System.IO.Path.Combine(package.resolvedPath, "RuntimeBridge", "UnityCliBridge.RuntimeBridge.asmdef");
            var asmdef = Newtonsoft.Json.Linq.JObject.Parse(System.IO.File.ReadAllText(path));
            var constraints = asmdef["defineConstraints"].Select(token => (string)token).ToArray();

            Assert.That(constraints, Does.Contain("UNITY_CLI_RUNTIME"));
            Assert.That(constraints, Does.Contain("DEVELOPMENT_BUILD || UNITY_EDITOR || UNITY_CLI_DEVELOPMENT_PLAYER"));
        }
    }
}
