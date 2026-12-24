using System;
using System.Collections;
using System.Linq;
using System.Reflection;
using System.Threading.Tasks;
using Newtonsoft.Json.Linq;
using NUnit.Framework;
using UnityCliBridge.RuntimeBridge;
using UnityCliBridge.Tools;

namespace UnityCliBridge.Tests.RuntimeBridge
{
    // Compiled only with UNITY_CLI_RUNTIME, the same constraint as the
    // RuntimeBridge assembly under test (see docs/development.md).
    public class RuntimeToolRegistryTests
    {
        [Test]
        public void AuthenticationPrefersStampAndOtherwiseGeneratesProcessToken()
        {
            var token = RuntimeAuthentication.ResolveToken(null);
            Assert.AreNotEqual(token, RuntimeAuthentication.ResolveToken(""));
            Assert.IsTrue(RuntimeAuthentication.IsAuthorized(token, null, RuntimeAuthentication.ResolveToken(token)));
            Assert.IsFalse(RuntimeAuthentication.IsAuthorized("other", "1", token));
        }

        [Test]
        public void PlayerDetailsOnlyExposeRequestedSharedMaterials()
        {
            var cube = UnityEngine.GameObject.CreatePrimitive(UnityEngine.PrimitiveType.Cube);
            cube.name = Guid.NewGuid().ToString();
            try
            {
                var material = cube.GetComponent<UnityEngine.MeshRenderer>().sharedMaterial;
                JToken Mesh(bool include)
                {
                    var result = RuntimeSceneHandlers.GetGameObjectDetails(new JObject
                    {
                        ["gameObjectName"] = cube.name, ["includeMaterials"] = include
                    });
                    return JObject.FromObject(result)["components"].Single(c => (string)c["type"] == "MeshRenderer");
                }
                Assert.IsNull(Mesh(false).SelectToken("properties.materials"));
                Assert.AreEqual(material.name, (string)Mesh(true).SelectToken("properties.materials[0]"));
            }
            finally { UnityEngine.Object.DestroyImmediate(cube); }
        }

        [SetUp]
        public void ResetCounter() => Fixtures.Calls = 0;

        [Test]
        public void OnlyToolsTargetingThePlayerAreServed()
        {
            var registry = Registry("PlayerOnly", "Both", "EditorOnly");
            CollectionAssert.AreEqual(new[] { "rt_fixture_both", "rt_fixture_player" },
                registry.DescribeCustom().Select(tool => (string)tool["name"]));
            Assert.IsTrue(registry.HasCustomTools);
            Assert.IsEmpty(registry.Warnings);
            Assert.AreEqual(0, Fixtures.Calls, "Discovery must never invoke user code");
        }

        [Test]
        public void DescriptorMatchesTheEditorRegistryShape()
        {
            var tool = Registry("Spawn").DescribeCustom().Single();
            Assert.AreEqual("rt_fixture_spawn", (string)tool["name"]);
            Assert.AreEqual("Create a light", (string)tool["description"]);
            Assert.AreEqual("custom", (string)tool["source"]);
            Assert.AreEqual("remote", (string)tool["executor"]);
            Assert.AreEqual(false, (bool)tool["mutating"]);
            var args = tool["params_schema"];
            Assert.AreEqual("object", (string)args["type"]);
            Assert.AreEqual(false, (bool)args["additionalProperties"]);
            CollectionAssert.AreEqual(new[] { "name" }, args["required"].Values<string>());
            Assert.AreEqual("string", (string)args["properties"]["name"]["type"]);
            Assert.AreEqual(1f, (float)args["properties"]["intensity"]["default"]);
        }

        [TestCase("ReservedName", "quit_player")]
        [TestCase("BadName", "Bad-Name")]
        [TestCase("Instance", "rt_fixture_instance")]
        [TestCase("NonPublic", "rt_fixture_nonpublic")]
        [TestCase("ReturnsTask", "rt_fixture_task")]
        [TestCase("ReturnsEnumerator", "rt_fixture_enumerator")]
        [TestCase("UnsupportedParameter", "rt_fixture_unsupported")]
        public void InvalidDeclarationsAreSkippedWithAWarning(string method, string name)
        {
            var registry = Registry(method, "Spawn");
            CollectionAssert.AreEqual(new[] { "rt_fixture_spawn" },
                registry.DescribeCustom().Select(tool => (string)tool["name"]), "One bad tool must not hide the others");
            Assert.AreEqual(1, registry.Warnings.Count(warning => warning.StartsWith($"Cannot register '{name}':")),
                string.Join("\n", registry.Warnings));
        }

        [Test]
        public void DuplicateNamesRejectEveryDeclaration()
        {
            var registry = Registry("DuplicateOne", "DuplicateTwo");
            Assert.IsEmpty(registry.DescribeCustom());
            StringAssert.Contains("multiple methods declare the same name", registry.Warnings.First());
        }

        [Test]
        public void EmptyRegistryPointsAtManagedStripping()
        {
            var registry = Registry("EditorOnly");
            Assert.IsFalse(registry.HasCustomTools);
            StringAssert.Contains("link.xml", registry.Warnings.Single());
        }

        [Test]
        public void InvocationBindsArgumentsAndDefaults()
        {
            var result = Invoke(Registry("Spawn"), "rt_fixture_spawn", new JObject { ["name"] = "Sun" });
            Assert.AreEqual("success", (string)result["status"], result.ToString());
            Assert.AreEqual("Sun", (string)result["result"]["name"]);
            Assert.AreEqual(1f, (float)result["result"]["intensity"]);
            Assert.AreEqual(1, Fixtures.Calls);
        }

        [TestCase("{}")]
        [TestCase("{\"name\":7}")]
        [TestCase("{\"name\":\"Sun\",\"intensity\":\"bright\"}")]
        [TestCase("{\"name\":\"Sun\",\"extra\":true}")]
        public void InvalidArgumentsAreRejectedBeforeInvocation(string parameters)
        {
            var result = Invoke(Registry("Spawn"), "rt_fixture_spawn", JObject.Parse(parameters));
            Assert.AreEqual("INVALID_ARGUMENT", (string)result["code"], result.ToString());
            Assert.AreEqual("rt_fixture_spawn", (string)result["details"]["tool"]);
            Assert.AreEqual(0, Fixtures.Calls);
        }

        [Test]
        public void ToolExceptionsAreReportedAndDoNotBreakTheRegistry()
        {
            var registry = Registry("Throws", "Spawn");
            var failed = Invoke(registry, "rt_fixture_throws", new JObject());
            Assert.AreEqual("CUSTOM_TOOL_FAILED", (string)failed["code"], failed.ToString());
            Assert.AreEqual("fixture failure", (string)failed["error"]);
            Assert.AreEqual(typeof(InvalidOperationException).FullName, (string)failed["details"]["exceptionType"]);
            Assert.AreEqual("success", (string)Invoke(registry, "rt_fixture_spawn", new JObject { ["name"] = "After" })["status"]);
        }

        [Test]
        public void BackgroundThreadsAreRefusedBeforeInvocation()
        {
            var registry = Registry("Spawn");
            var response = Task.Run(() =>
            {
                registry.TryHandle(Command("rt_fixture_spawn", new JObject { ["name"] = "Sun" }), out var text);
                return text;
            }).GetAwaiter().GetResult();
            Assert.AreEqual("PRECONDITION_FAILED", (string)JObject.Parse(response)["code"], response);
            Assert.AreEqual(0, Fixtures.Calls);
        }

        [Test]
        public void UnknownToolsFallThroughToTheRouter()
        {
            Assert.IsFalse(Registry("Spawn").TryHandle(Command("not_registered", new JObject()), out var response));
            Assert.IsNull(response);
        }

        [TestCase("input_keyboard")]
        [TestCase("input_mouse")]
        [TestCase("input_gamepad")]
        [TestCase("input_touch")]
        [TestCase("create_input_sequence")]
        public void InputToolsAreReservedAndMutating(string name)
        {
            CollectionAssert.Contains(RuntimeToolRegistry.BuiltinNames, name);
            Assert.IsTrue((bool)RuntimeToolRegistry.DescribeBuiltins().Single(t => (string)t["name"] == name)["mutating"]);
        }

        [Test]
        public void BuiltinDescriptorsCoverExactlyTheReservedNames()
        {
            var builtins = RuntimeToolRegistry.DescribeBuiltins();
            CollectionAssert.AreEquivalent(RuntimeToolRegistry.BuiltinNames, builtins.Select(tool => (string)tool["name"]));
            foreach (var tool in builtins)
            {
                Assert.AreEqual("builtin", (string)tool["source"], (string)tool["name"]);
                Assert.AreEqual(false, (bool)tool["params_schema"]["additionalProperties"], (string)tool["name"]);
            }
        }

        private static RuntimeToolRegistry Registry(params string[] methods) => new RuntimeToolRegistry(
            methods.Select(name => typeof(Fixtures).GetMethod(name,
                BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Static | BindingFlags.Instance)),
            RuntimeToolRegistry.BuiltinNames);

        private static RuntimeCommand Command(string type, JObject parameters) =>
            new RuntimeCommand { Id = "test", Type = type, Parameters = parameters };

        private static JObject Invoke(RuntimeToolRegistry registry, string type, JObject parameters)
        {
            Assert.IsTrue(registry.TryHandle(Command(type, parameters), out var response));
            return JObject.Parse(response);
        }

        // Player-only fixtures are ignored by the live Editor registry. Both is a
        // real no-op Editor tool while this assembly is compiled; EditorOnly is
        // non-public so the Editor registry rejects it instead of serving it.
        public class Fixtures
        {
            public static int Calls;

            [UnityCliTool("rt_fixture_player", Targets = ToolTargets.Player)]
            public static string PlayerOnly() => "player";

            [UnityCliTool("rt_fixture_both", Targets = ToolTargets.Both, Mutating = false)]
            public static string Both() => "both";

            [UnityCliTool("rt_fixture_editor")]
            internal static string EditorOnly() => "editor";

            [UnityCliTool("rt_fixture_spawn", Description = "Create a light", Mutating = false, Targets = ToolTargets.Player)]
            public static object Spawn(string name, float intensity = 1f)
            {
                Calls++;
                return new { name, intensity };
            }

            [UnityCliTool("rt_fixture_throws", Targets = ToolTargets.Player)]
            public static void Throws() => throw new InvalidOperationException("fixture failure");

            [UnityCliTool("quit_player", Targets = ToolTargets.Player)]
            public static void ReservedName() { }

            [UnityCliTool("Bad-Name", Targets = ToolTargets.Player)]
            public static void BadName() { }

            [UnityCliTool("rt_fixture_instance", Targets = ToolTargets.Player)]
            public void Instance() { }

            [UnityCliTool("rt_fixture_nonpublic", Targets = ToolTargets.Player)]
            internal static void NonPublic() { }

            [UnityCliTool("rt_fixture_task", Targets = ToolTargets.Player)]
            public static Task ReturnsTask() => Task.CompletedTask;

            [UnityCliTool("rt_fixture_enumerator", Targets = ToolTargets.Player)]
            public static IEnumerator ReturnsEnumerator() => null;

            [UnityCliTool("rt_fixture_unsupported", Targets = ToolTargets.Player)]
            public static void UnsupportedParameter(Fixtures value) { }

            [UnityCliTool("rt_fixture_duplicate", Targets = ToolTargets.Player)]
            public static void DuplicateOne() { }

            [UnityCliTool("rt_fixture_duplicate", Targets = ToolTargets.Player)]
            public static void DuplicateTwo() { }
        }
    }
}
