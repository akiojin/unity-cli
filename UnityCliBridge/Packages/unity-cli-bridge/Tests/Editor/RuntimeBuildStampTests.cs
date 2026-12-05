using System;
using System.Linq;
using NUnit.Framework;
using UnityEditor;
using UnityEditor.Build;

namespace UnityCliBridge.Tests.Editor
{
    public class RuntimeBuildStampTests
    {
        [Test]
        public void RuntimeBuildStamp_IsDiscoverableAndConstructible()
        {
            var callback = TypeCache.GetTypesDerivedFrom<IPreprocessBuildWithReport>()
                .SingleOrDefault(type => type.FullName == "UnityCliBridge.RuntimeBuildStamp" &&
                    type.Assembly.GetName().Name == "UnityCliBridge.Editor");

            Assert.That(callback, Is.Not.Null);
            Assert.That(Activator.CreateInstance(callback), Is.InstanceOf<IPostprocessBuildWithReport>());
        }
    }
}
