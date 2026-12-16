using System;
using System.Reflection;
using Newtonsoft.Json;
using NUnit.Framework;
using UnityCliBridge.Core.Settings;
using UnityCliBridge.Helpers;

namespace UnityCliBridge.Tests
{
    public class LegacyCodeSettingsTests
    {
#pragma warning disable CS0618 // Exercise the compatibility API.
        [Test]
        public void LegacyCodeApisRemainCallableWithDeprecationWarnings()
        {
            foreach (var member in new MemberInfo[] {
                typeof(UnityCliBridgeSettings),
                typeof(CSharpTextFilter),
                typeof(PathPolicy).GetMethod(nameof(PathPolicy.IsAllowedWritePath))
            })
            {
                var warning = member.GetCustomAttribute<ObsoleteAttribute>();
                Assert.IsNotNull(warning, member.Name);
                Assert.IsFalse(warning.IsError, member.Name);
            }
        }

        [Test]
        public void LegacyJsonPreservesExplicitValuesAndDefaults()
        {
            Assert.AreEqual("ProjectSettings/UnityCliBridgeSettings.json", UnityCliBridgeSettings.SettingsPath);
            var settings = JsonConvert.DeserializeObject<UnityCliBridgeSettings>(
                @"{""tokenBudget"":{""maxBytes"":512},""searchDefaults"":{""maxResults"":7},
                   ""writePolicy"":{""allowAssets"":false},""storePath"":""legacy-index""}");
            Assert.AreEqual(512, settings.tokenBudget.maxBytes);
            Assert.AreEqual(7, settings.searchDefaults.maxResults);
            Assert.IsFalse(settings.writePolicy.allowAssets);
            Assert.IsTrue(settings.writePolicy.allowEmbeddedPackages);
            Assert.AreEqual("legacy-index", settings.storePath);
        }
#pragma warning restore CS0618
    }
}
