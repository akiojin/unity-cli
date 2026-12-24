using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Threading;
using System.Threading.Tasks;
using Newtonsoft.Json.Linq;
using UnityCliBridge.Tools;
using UnityEngine;

namespace UnityCliBridge.RuntimeBridge
{
    /// <summary>
    /// Player counterpart of the Editor's CustomToolRegistry. Discovery uses
    /// reflection over the loaded assemblies (TypeCache is Editor-only), but
    /// the validation rules — name shape, public static synchronous
    /// non-generic methods, supported parameter types, duplicate and reserved
    /// name rejection — are intentionally identical to the Editor registry,
    /// and argument binding reuses the shared CustomToolParameter
    /// (design §4.5). Only tools whose Targets include Player are served.
    /// </summary>
    internal sealed class RuntimeToolRegistry
    {
        private sealed class Entry
        {
            internal MethodInfo Method;
            internal CustomToolParameter[] Parameters;
            internal JObject Descriptor;
        }

        /// <summary>Builtin runtime tool names (design §4.5 minimum set).</summary>
        internal static readonly string[] BuiltinNames =
        {
            "ping", "list_tools", "get_logs", "clear_logs", "get_hierarchy",
            "find_gameobject", "get_gameobject_details", "get_component_values",
            "take_screenshot", "quit_player", "start_frame_trace", "stop_frame_trace", "get_frame_trace",
            "input_keyboard", "input_mouse", "input_touch", "input_gamepad", "create_input_sequence"
        };

        private static readonly int MainThreadId = Thread.CurrentThread.ManagedThreadId;
        private readonly Dictionary<string, Entry> tools = new Dictionary<string, Entry>(StringComparer.Ordinal);
        private readonly List<string> warnings = new List<string>();

        internal IReadOnlyList<string> Warnings => warnings;

        internal RuntimeToolRegistry(IEnumerable<MethodInfo> methods, IEnumerable<string> reservedNames)
        {
            var reserved = new HashSet<string>(reservedNames, StringComparer.OrdinalIgnoreCase);
            var candidates = methods.Select(method => new { Method = method, Attribute = method.GetCustomAttribute<UnityCliToolAttribute>() })
                .Where(candidate => candidate.Attribute != null)
                .Where(candidate => (candidate.Attribute.Targets & ToolTargets.Player) != 0)
                .GroupBy(candidate => candidate.Attribute.Name ?? "", StringComparer.OrdinalIgnoreCase)
                .OrderBy(group => group.Key, StringComparer.Ordinal);
            foreach (var group in candidates)
            {
                var name = group.Key;
                try
                {
                    if (reserved.Contains(name)) throw new ArgumentException("name is reserved by a builtin tool");
                    if (group.Count() != 1) throw new ArgumentException("multiple methods declare the same name");
                    if (name.Length == 0 || name[0] < 'a' || name[0] > 'z'
                        || name.Any(c => !(c >= 'a' && c <= 'z') && !(c >= '0' && c <= '9') && c != '_'))
                        throw new ArgumentException("name must match [a-z][a-z0-9_]*");
                    var candidate = group.Single();
                    var method = candidate.Method;
                    if (!method.IsPublic || !method.IsStatic || method.ContainsGenericParameters
                        || method.DeclaringType.ContainsGenericParameters
                        || typeof(Task).IsAssignableFrom(method.ReturnType)
                        || typeof(System.Collections.IEnumerator).IsAssignableFrom(method.ReturnType)
                        || method.IsDefined(typeof(AsyncStateMachineAttribute), false))
                        throw new ArgumentException("method must be public static, synchronous and non-generic");
                    var parameters = method.GetParameters().Select(parameter => new CustomToolParameter(parameter)).ToArray();
                    var properties = new JObject();
                    foreach (var parameter in parameters) properties[parameter.Name] = parameter.Schema;
                    tools.Add(name, new Entry
                    {
                        Method = method,
                        Parameters = parameters,
                        Descriptor = new JObject
                        {
                            ["name"] = name,
                            ["description"] = candidate.Attribute.Description ?? method.Name,
                            ["source"] = "custom", ["executor"] = "remote",
                            ["mutating"] = candidate.Attribute.Mutating,
                            ["params_schema"] = new JObject
                            {
                                ["type"] = "object", ["properties"] = properties,
                                ["required"] = new JArray(parameters.Where(parameter => parameter.Required).Select(parameter => parameter.Name)),
                                ["additionalProperties"] = false
                            },
                            ["response_schema"] = new JObject()
                        }
                    });
                }
                catch (ArgumentException error)
                {
                    warnings.Add($"Cannot register '{name}': {error.Message}");
                    Debug.LogWarning($"[unity-cli] Cannot register runtime tool '{name}': {error.Message}");
                }
            }
            if (tools.Count == 0)
            {
                warnings.Add("No Player tools were found. If tools exist but were stripped, " +
                    "add the RuntimeBridge/link.xml preserve entries for their assemblies (Managed Stripping).");
            }
        }

        /// <summary>
        /// Builds the registry by scanning every loaded assembly. Must be
        /// called on the main thread (the registry refuses background calls,
        /// like the Editor registry). Assemblies that fail to enumerate
        /// (stripped or partially loaded) are skipped with a warning instead
        /// of failing the whole scan.
        /// </summary>
        internal static RuntimeToolRegistry Build()
        {
            var methods = new List<MethodInfo>();
            foreach (var assembly in AppDomain.CurrentDomain.GetAssemblies())
            {
                Type[] types;
                try
                {
                    types = assembly.GetTypes();
                }
                catch (ReflectionTypeLoadException ex)
                {
                    types = ex.Types.Where(type => type != null).ToArray();
                }
                catch (Exception ex)
                {
                    Debug.LogWarning($"[unity-cli] Skipping assembly {assembly.GetName().Name} during tool scan: {ex.Message}");
                    continue;
                }
                foreach (var type in types)
                {
                    if (type == null) continue;
                    foreach (var method in type.GetMethods(
                        BindingFlags.Public | BindingFlags.NonPublic |
                        BindingFlags.Static | BindingFlags.Instance | BindingFlags.DeclaredOnly))
                    {
                        if (method.GetCustomAttribute<UnityCliToolAttribute>() != null)
                        {
                            methods.Add(method);
                        }
                    }
                }
            }
            return new RuntimeToolRegistry(methods, BuiltinNames);
        }

        internal JArray DescribeCustom() => new JArray(tools.Values.Select(entry => entry.Descriptor.DeepClone()));

        internal bool HasCustomTools => tools.Count > 0;

        internal bool TryHandle(RuntimeCommand command, out string response)
        {
            response = null;
            if (command?.Type == null || !tools.TryGetValue(command.Type, out var entry)) return false;
            if (Thread.CurrentThread.ManagedThreadId != MainThreadId)
            {
                response = RuntimeResponse.ErrorResult(command.Id, "Custom tools require the Unity main thread", "PRECONDITION_FAILED");
                return true;
            }
            object[] arguments;
            try
            {
                var parameters = command.Parameters ?? new JObject();
                var unknown = parameters.Properties().FirstOrDefault(property => !entry.Parameters.Any(parameter => parameter.Name == property.Name));
                if (unknown != null) throw new ArgumentException($"Unknown argument '{unknown.Name}'");
                arguments = entry.Parameters.Select(parameter => parameter.Bind(parameters)).ToArray();
            }
            catch (ArgumentException error)
            {
                response = RuntimeResponse.ErrorResult(command.Id, error.Message, "INVALID_ARGUMENT", new { tool = command.Type });
                return true;
            }
            try
            {
                response = RuntimeResponse.SuccessResult(command.Id, entry.Method.Invoke(null, arguments));
            }
            catch (Exception error)
            {
                var cause = error is TargetInvocationException invocation ? invocation.InnerException ?? error : error;
                response = RuntimeResponse.ErrorResult(command.Id, cause.Message, "CUSTOM_TOOL_FAILED",
                    new { tool = command.Type, exceptionType = cause.GetType().FullName });
            }
            return true;
        }

        // ----- Builtin descriptors (design §4.5; schemas mirror the Rust catalog) -----

        internal static JArray DescribeBuiltins()
        {
            var tools = new JArray
            {
                Builtin("ping", "Check Unity Player connectivity", false,
                    Props(("message", new JObject { ["type"] = "string" }))),
                Builtin("list_tools", "List the tools this Player exposes", false, Props()),
                Builtin("get_logs", "Get captured runtime logs (most recent first)", false,
                    Props(("count", IntSchema()), ("type", new JObject { ["type"] = "string" }),
                        ("includeStackTrace", BoolSchema()))),
                Builtin("clear_logs", "Clear captured runtime logs", true, Props()),
                Builtin("get_hierarchy", "Get scene hierarchy tree", false,
                    Props(("rootPath", StrSchema()), ("includeInactive", BoolSchema()), ("maxDepth", IntSchema()),
                        ("includeComponents", BoolSchema()), ("includeTransform", BoolSchema()),
                        ("includeTags", BoolSchema()), ("includeLayers", BoolSchema()),
                        ("nameOnly", BoolSchema()), ("maxObjects", IntSchema()))),
                Builtin("find_gameobject", "Find GameObjects by name or criteria", false,
                    Props(("name", StrSchema()), ("tag", StrSchema()), ("layer", IntSchema()), ("exactMatch", BoolSchema()))),
                Builtin("get_gameobject_details", "Get detailed GameObject info", false,
                    Props(("gameObjectName", StrSchema()), ("path", StrSchema()), ("includeChildren", BoolSchema()),
                        ("includeComponents", BoolSchema()), ("includeMaterials", BoolSchema()), ("maxDepth", IntSchema()))),
                Builtin("get_component_values", "Get component field values", false,
                    Props(("gameObjectName", StrSchema()), ("componentType", StrSchema()), ("componentIndex", IntSchema()),
                        ("includePrivateFields", BoolSchema()), ("includeInherited", BoolSchema())),
                    new[] { "gameObjectName", "componentType" }),
                Builtin("take_screenshot", "Capture a screenshot of the running Player (PNG, base64)", false,
                    Props(("superSize", IntSchema()))),
                Builtin("quit_player", "Quit the running Player", true, Props()),
                Input("input_keyboard", "press,release", "key"),
                Input("input_mouse", "move,scroll,button,click", "button", "buttonAction", "x", "y", "absolute", "deltaX", "deltaY"),
                Input("input_gamepad", "button,stick,trigger", "button", "buttonAction", "stick", "x", "y", "trigger", "value"),
                Input("input_touch", "tap,swipe", "touchId", "x", "y", "startX", "startY", "endX", "endY", "duration"),
                Builtin("create_input_sequence", "Schedule, inspect or cancel Dynamic frame input", true,
                    Props(("operation", StrSchema()), ("sequenceId", StrSchema()), ("clock", StrSchema()), ("mode", StrSchema()),
                        ("sequence", new JObject
                        {
                            ["type"] = "array",
                            ["items"] = new JObject
                            {
                                ["type"] = "object", ["required"] = new JArray("type", "params", "frameOffset"),
                                ["properties"] = Props(("type", StrSchema()), ("params", new JObject { ["type"] = "object" }),
                                    ("frameOffset", IntSchema()))
                            }
                        }))),
                Builtin("start_frame_trace", "Record frames locally in a bounded buffer", true,
                    Props(("mode", StrSchema()), ("capacity", IntSchema()),
                        ("budgetMs", new JObject { ["type"] = "number" })), new[] { "mode" }),
                Builtin("stop_frame_trace", "Freeze the active frame trace", true, Props()),
                Builtin("get_frame_trace", "Read stopped frames and statistics over an inclusive range", false,
                    Props(("fromFrame", IntSchema()), ("toFrame", IntSchema()), ("offset", IntSchema()), ("limit", IntSchema()))),
            };
            return tools;
        }

        private static JObject Input(string name, string actions, params string[] fields)
        {
            var properties = Props(("action", new JObject { ["type"] = "string", ["enum"] = new JArray(actions.Split(',')) }),
                ("mode", StrSchema()), ("holdSeconds", new JObject { ["type"] = "number" }));
            foreach (var field in fields)
            {
                switch (field)
                {
                    case "button": case "buttonAction": case "key": case "stick": case "trigger":
                        properties[field] = StrSchema(); break;
                    case "absolute": properties[field] = BoolSchema(); break;
                    case "touchId": properties[field] = IntSchema(); break;
                    default: properties[field] = new JObject { ["type"] = "number" }; break;
                }
            }
            return Builtin(name, "Apply virtual input on the next Dynamic update", true, properties, new[] { "action" });
        }

        private static JObject StrSchema() => new JObject { ["type"] = "string" };
        private static JObject IntSchema() => new JObject { ["type"] = "integer" };
        private static JObject BoolSchema() => new JObject { ["type"] = "boolean" };

        private static JObject Props(params (string name, JObject schema)[] properties)
        {
            var result = new JObject();
            foreach (var (name, schema) in properties) result[name] = schema;
            return result;
        }

        private static JObject Builtin(string name, string description, bool mutating, JObject properties, string[] required = null)
        {
            return new JObject
            {
                ["name"] = name,
                ["description"] = description,
                ["source"] = "builtin", ["executor"] = "remote",
                ["mutating"] = mutating,
                ["params_schema"] = new JObject
                {
                    ["type"] = "object", ["properties"] = properties,
                    ["required"] = new JArray(required ?? Array.Empty<string>()),
                    ["additionalProperties"] = false
                },
                ["response_schema"] = new JObject()
            };
        }
    }
}
