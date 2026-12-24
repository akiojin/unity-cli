// SPDX-License-Identifier: UNLICENSED
using System.Runtime.CompilerServices;

// Issue #577: the shared tool model (UnityCliBridge.Tools) lives in this
// Runtime assembly so both the Editor bridge and the Player runtime bridge
// use one implementation. CustomToolParameter stays internal; the two
// consumer assemblies are granted access explicitly.
[assembly: InternalsVisibleTo("UnityCliBridge.Editor")]
[assembly: InternalsVisibleTo("UnityCliBridge.RuntimeBridge")]
[assembly: InternalsVisibleTo("UnityCliBridge.Tests")]
[assembly: InternalsVisibleTo("UnityCliBridge.PlayModeTests")]
