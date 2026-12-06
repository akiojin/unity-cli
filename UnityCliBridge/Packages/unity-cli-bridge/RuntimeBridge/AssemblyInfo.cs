// SPDX-License-Identifier: UNLICENSED
using System.Runtime.CompilerServices;

// The registry and command types stay internal; only the EditMode tests that
// compile under the same UNITY_CLI_RUNTIME constraint are granted access.
[assembly: InternalsVisibleTo("UnityCliBridge.RuntimeBridge.Tests")]
