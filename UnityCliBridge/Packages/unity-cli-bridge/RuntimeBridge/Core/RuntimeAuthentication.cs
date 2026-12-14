using System;
using System.Security.Cryptography;

namespace UnityCliBridge.RuntimeBridge
{
    /// <summary>
    /// Per-build mobile token or per-process random token, mirroring the Editor bridge's
    /// BridgeAuthentication (same 32-byte token, same constant-time compare,
    /// same UNITY_CLI_ALLOW_UNAUTHENTICATED=1 opt-out) so CLI auth handling
    /// is identical for Editor and Player endpoints (design §4.3).
    /// </summary>
    internal static class RuntimeAuthentication
    {
        internal const string OptOutVariable = "UNITY_CLI_ALLOW_UNAUTHENTICATED";
#if (UNITY_IOS || UNITY_ANDROID) && !UNITY_EDITOR
        internal static readonly string Token = ResolveToken(RuntimeStamp.AuthToken);
#else
        internal static readonly string Token = ResolveToken(null);
#endif

        internal static string ResolveToken(string stamp)
        {
            if (!string.IsNullOrEmpty(stamp)) return stamp;
            var bytes = new byte[32];
            using (var random = RandomNumberGenerator.Create()) random.GetBytes(bytes);
            return Convert.ToBase64String(bytes);
        }

        internal static bool IsAuthorized(string supplied)
        {
            return IsAuthorized(supplied, Environment.GetEnvironmentVariable(OptOutVariable));
        }

        internal static bool IsAuthorized(string supplied, string optOut)
            => IsAuthorized(supplied, optOut, Token);

        internal static bool IsAuthorized(string supplied, string optOut, string expected)
        {
            // A wrong credential is never silently downgraded to legacy access.
            if (string.IsNullOrEmpty(supplied)) return optOut == "1";
            if (supplied.Length != expected.Length) return false;
            var difference = 0;
            for (var i = 0; i < expected.Length; i++) difference |= supplied[i] ^ expected[i];
            return difference == 0;
        }
    }
}
