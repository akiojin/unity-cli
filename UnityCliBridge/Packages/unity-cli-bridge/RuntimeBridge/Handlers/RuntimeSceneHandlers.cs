using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using Newtonsoft.Json.Linq;
using UnityEngine;
using UnityEngine.SceneManagement;

namespace UnityCliBridge.RuntimeBridge
{
    /// <summary>
    /// Runtime (Player) versions of the Editor bridge's read-only scene
    /// handlers. Parameter names and result shapes mirror
    /// GameObjectHandler.FindGameObjects/GetHierarchy and
    /// SceneAnalysisHandler.GetGameObjectDetails/GetComponentValues so the
    /// CLI sees the same tools on both endpoints; Editor-only concepts
    /// (prefab stage, Undo, Selection, asset paths) are omitted.
    /// </summary>
    internal static class RuntimeSceneHandlers
    {
        // ----- find_gameobject -----

        internal static object FindGameObjects(JObject parameters)
        {
            try
            {
                string name = parameters?["name"]?.ToString();
                string tag = parameters?["tag"]?.ToString();
                int? layer = parameters?["layer"]?.ToObject<int?>();
                bool exactMatch = parameters?["exactMatch"]?.ToObject<bool>() ?? false;

                var results = new List<object>();
                foreach (var obj in AllSceneObjects())
                {
                    bool matches = true;
                    if (!string.IsNullOrEmpty(name))
                    {
                        matches &= exactMatch
                            ? obj.name == name
                            : obj.name.IndexOf(name, StringComparison.OrdinalIgnoreCase) >= 0;
                    }
                    if (!string.IsNullOrEmpty(tag))
                    {
                        matches &= obj.CompareTag(tag);
                    }
                    if (layer.HasValue)
                    {
                        matches &= obj.layer == layer.Value;
                    }
                    if (matches)
                    {
                        results.Add(new
                        {
                            id = GetInstanceId(obj),
                            name = obj.name,
                            path = GetGameObjectPath(obj),
                            tag = obj.tag,
                            layer = obj.layer,
                            isActive = obj.activeSelf,
                            transform = new
                            {
                                position = SerializeVector3(obj.transform.position),
                                rotation = SerializeVector3(obj.transform.rotation.eulerAngles),
                                scale = SerializeVector3(obj.transform.localScale)
                            }
                        });
                    }
                }
                return new { count = results.Count, objects = results };
            }
            catch (Exception ex)
            {
                return new { error = $"Failed to find GameObjects: {ex.Message}" };
            }
        }

        // ----- get_hierarchy -----

        private sealed class ObjectCounter
        {
            internal int MaxObjects;
            internal int CurrentCount;
        }

        internal static object GetHierarchy(JObject parameters)
        {
            try
            {
                string rootPath = parameters?["rootPath"]?.ToString();
                bool includeInactive = parameters?["includeInactive"]?.ToObject<bool>() ?? true;
                int maxDepth = parameters?["maxDepth"]?.ToObject<int>() ?? 0;
                bool includeComponents = parameters?["includeComponents"]?.ToObject<bool>() ?? false;
                bool includeTransform = parameters?["includeTransform"]?.ToObject<bool>() ?? false;
                bool includeTags = parameters?["includeTags"]?.ToObject<bool>() ?? false;
                bool includeLayers = parameters?["includeLayers"]?.ToObject<bool>() ?? false;
                bool nameOnly = parameters?["nameOnly"]?.ToObject<bool>() ?? false;
                int maxObjects = parameters?["maxObjects"]?.ToObject<int>() ?? 100;

                var hierarchy = new List<object>();
                var counter = new ObjectCounter { MaxObjects = maxObjects, CurrentCount = 0 };

                if (!string.IsNullOrEmpty(rootPath))
                {
                    var rootObject = FindGameObjectByPath(rootPath);
                    if (rootObject == null)
                    {
                        return new { error = $"GameObject not found at path: {rootPath}" };
                    }
                    foreach (Transform child in rootObject.transform)
                    {
                        if (!includeInactive && !child.gameObject.activeInHierarchy) continue;
                        if (counter.MaxObjects > 0 && counter.CurrentCount >= counter.MaxObjects) break;
                        var node = BuildHierarchyNode(child.gameObject, 0, maxDepth, includeInactive,
                            includeComponents, includeTransform, includeTags, includeLayers, nameOnly, counter);
                        if (node == null) break;
                        hierarchy.Add(node);
                    }
                }
                else
                {
                    // All loaded scenes contribute their roots (the Editor
                    // version reports the active scene / prefab stage only).
                    for (int i = 0; i < SceneManager.sceneCount; i++)
                    {
                        var scene = SceneManager.GetSceneAt(i);
                        if (!scene.isLoaded) continue;
                        foreach (var root in scene.GetRootGameObjects())
                        {
                            if (!includeInactive && !root.activeInHierarchy) continue;
                            if (counter.MaxObjects > 0 && counter.CurrentCount >= counter.MaxObjects) break;
                            var node = BuildHierarchyNode(root, 0, maxDepth, includeInactive,
                                includeComponents, includeTransform, includeTags, includeLayers, nameOnly, counter);
                            if (node == null) break;
                            hierarchy.Add(node);
                        }
                    }
                }

                var result = new Dictionary<string, object>
                {
                    ["sceneName"] = SceneManager.GetActiveScene().name,
                    ["objectCount"] = hierarchy.Count,
                    ["hierarchy"] = hierarchy
                };
                if (counter.MaxObjects > 0 && counter.CurrentCount >= counter.MaxObjects)
                {
                    result["truncated"] = true;
                    result["maxObjectsReached"] = counter.MaxObjects;
                    result["message"] = $"Hierarchy truncated at {counter.MaxObjects} objects to prevent response size overflow";
                }
                return result;
            }
            catch (Exception ex)
            {
                return new { error = $"Failed to get hierarchy: {ex.Message}" };
            }
        }

        private static object BuildHierarchyNode(GameObject obj, int currentDepth, int maxDepth, bool includeInactive,
            bool includeComponents, bool includeTransform, bool includeTags, bool includeLayers, bool nameOnly,
            ObjectCounter counter)
        {
            counter.CurrentCount++;
            if (counter.MaxObjects > 0 && counter.CurrentCount > counter.MaxObjects)
            {
                counter.CurrentCount--;
                return null;
            }

            if (nameOnly)
            {
                var minimalNode = new Dictionary<string, object>
                {
                    ["name"] = obj.name,
                    ["path"] = GetGameObjectPath(obj)
                };
                AddChildren(minimalNode, obj, currentDepth, maxDepth, includeInactive, includeComponents,
                    includeTransform, includeTags, includeLayers, nameOnly, counter);
                return minimalNode;
            }

            var node = new Dictionary<string, object>
            {
                ["name"] = obj.name,
                ["path"] = GetGameObjectPath(obj),
                ["isActive"] = obj.activeSelf
            };
            if (includeTags) node["tag"] = obj.tag;
            if (includeLayers) node["layer"] = obj.layer;
            if (includeTransform)
            {
                node["transform"] = new
                {
                    position = SerializeVector3(obj.transform.position),
                    rotation = SerializeVector3(obj.transform.rotation.eulerAngles),
                    scale = SerializeVector3(obj.transform.localScale)
                };
            }
            if (includeComponents)
            {
                var componentList = new List<string>();
                foreach (var comp in obj.GetComponents<Component>())
                {
                    if (comp != null) componentList.Add(comp.GetType().Name);
                }
                node["components"] = componentList;
            }
            AddChildren(node, obj, currentDepth, maxDepth, includeInactive, includeComponents,
                includeTransform, includeTags, includeLayers, nameOnly, counter);
            return node;
        }

        private static void AddChildren(Dictionary<string, object> node, GameObject obj, int currentDepth, int maxDepth,
            bool includeInactive, bool includeComponents, bool includeTransform, bool includeTags, bool includeLayers,
            bool nameOnly, ObjectCounter counter)
        {
            if (!(maxDepth < 0 || currentDepth < maxDepth)) return;
            var children = new List<object>();
            foreach (Transform child in obj.transform)
            {
                if (!includeInactive && !child.gameObject.activeInHierarchy) continue;
                if (counter.MaxObjects > 0 && counter.CurrentCount >= counter.MaxObjects) break;
                var childNode = BuildHierarchyNode(child.gameObject, currentDepth + 1, maxDepth, includeInactive,
                    includeComponents, includeTransform, includeTags, includeLayers, nameOnly, counter);
                if (childNode != null) children.Add(childNode);
            }
            if (children.Count > 0) node["children"] = children;
        }

        // ----- get_gameobject_details -----

        internal static object GetGameObjectDetails(JObject parameters)
        {
            try
            {
                var gameObjectName = parameters?["gameObjectName"]?.ToString();
                var path = parameters?["path"]?.ToString();
                var includeChildren = parameters?["includeChildren"]?.ToObject<bool>() ?? false;
                var includeComponents = parameters?["includeComponents"]?.ToObject<bool>() ?? true;
                var maxDepth = parameters?["maxDepth"]?.ToObject<int>() ?? 3;

                if (string.IsNullOrEmpty(gameObjectName) && string.IsNullOrEmpty(path))
                {
                    return new { error = "Either gameObjectName or path must be provided" };
                }

                GameObject targetObject = null;
                if (!string.IsNullOrEmpty(path))
                {
                    targetObject = FindGameObjectByPath(path) ?? GameObject.Find(path);
                }
                else
                {
                    targetObject = GameObject.Find(gameObjectName)
                        ?? AllSceneObjects().FirstOrDefault(go => go.name == gameObjectName);
                }

                if (targetObject == null)
                {
                    var identifier = !string.IsNullOrEmpty(path) ? path : gameObjectName;
                    return new { error = $"GameObject not found: {identifier}" };
                }

                var result = new Dictionary<string, object>
                {
                    ["name"] = targetObject.name,
                    ["path"] = GetGameObjectPath(targetObject),
                    ["isActive"] = targetObject.activeSelf,
                    ["isStatic"] = targetObject.isStatic,
                    ["tag"] = targetObject.tag,
                    ["layer"] = LayerMask.LayerToName(targetObject.layer)
                };

                var transform = targetObject.transform;
                result["transform"] = new
                {
                    position = SerializeVector3(transform.localPosition),
                    rotation = SerializeVector3(transform.localEulerAngles),
                    scale = SerializeVector3(transform.localScale),
                    worldPosition = SerializeVector3(transform.position)
                };

                if (includeComponents)
                {
                    var components = new List<object>();
                    foreach (var component in targetObject.GetComponents<Component>())
                    {
                        if (component == null) continue;
                        var componentData = new Dictionary<string, object>
                        {
                            ["type"] = component.GetType().Name
                        };
                        if (component is Behaviour behaviour) componentData["enabled"] = behaviour.enabled;
                        else if (component is Renderer renderer) componentData["enabled"] = renderer.enabled;
                        components.Add(componentData);
                    }
                    result["components"] = components;
                }

                if (includeChildren && maxDepth > 0)
                {
                    var children = new List<object>();
                    foreach (Transform child in transform)
                    {
                        children.Add(GetChildDetails(child.gameObject, maxDepth - 1, includeComponents));
                    }
                    result["children"] = children;
                }

                var componentCount = includeComponents && result.TryGetValue("components", out var comps)
                    ? ((List<object>)comps).Count : 0;
                var summary = $"GameObject \"{targetObject.name}\"";
                if (componentCount > 0) summary += $" with {componentCount} component{(componentCount != 1 ? "s" : "")}";
                if (transform.childCount > 0) summary += $" and {transform.childCount} child{(transform.childCount != 1 ? "ren" : "")}";
                summary += $" at {result["path"]}";
                result["summary"] = summary;
                return result;
            }
            catch (Exception ex)
            {
                return new { error = $"Failed to get GameObject details: {ex.Message}" };
            }
        }

        private static object GetChildDetails(GameObject obj, int depth, bool includeComponents)
        {
            var data = new Dictionary<string, object>
            {
                ["name"] = obj.name,
                ["path"] = GetGameObjectPath(obj),
                ["isActive"] = obj.activeSelf
            };
            if (includeComponents)
            {
                data["components"] = obj.GetComponents<Component>()
                    .Where(component => component != null)
                    .Select(component => component.GetType().Name)
                    .ToList();
            }
            if (depth > 0 && obj.transform.childCount > 0)
            {
                var children = new List<object>();
                foreach (Transform child in obj.transform)
                {
                    children.Add(GetChildDetails(child.gameObject, depth - 1, includeComponents));
                }
                data["children"] = children;
            }
            return data;
        }

        // ----- get_component_values -----

        internal static object GetComponentValues(JObject parameters)
        {
            try
            {
                var gameObjectName = parameters?["gameObjectName"]?.ToString();
                var componentType = parameters?["componentType"]?.ToString();
                var componentIndex = parameters?["componentIndex"]?.ToObject<int>() ?? 0;
                var includePrivateFields = parameters?["includePrivateFields"]?.ToObject<bool>() ?? false;
                var includeInherited = parameters?["includeInherited"]?.ToObject<bool>() ?? true;

                if (string.IsNullOrEmpty(gameObjectName)) return new { error = "gameObjectName is required" };
                if (string.IsNullOrEmpty(componentType)) return new { error = "componentType is required" };
                if (componentIndex < 0) return new { error = "componentIndex must be non-negative" };

                var targetObject = GameObject.Find(gameObjectName)
                    ?? AllSceneObjects().FirstOrDefault(go => go.name == gameObjectName);
                if (targetObject == null) return new { error = $"GameObject not found: {gameObjectName}" };

                var matching = targetObject.GetComponents<Component>()
                    .Where(component => component != null && component.GetType().Name == componentType)
                    .ToList();
                if (matching.Count == 0) return new { error = $"Component not found: {componentType} on GameObject \"{gameObjectName}\"" };
                if (componentIndex >= matching.Count)
                    return new { error = $"Component index {componentIndex} out of range. GameObject has {matching.Count} {componentType} component(s)" };

                var targetComponent = matching[componentIndex];
                var type = targetComponent.GetType();
                var flags = BindingFlags.Public | BindingFlags.Instance
                    | (includeInherited ? 0 : BindingFlags.DeclaredOnly);
                var propertyFlags = flags | (includePrivateFields ? BindingFlags.NonPublic : 0);

                var properties = new Dictionary<string, object>();
                foreach (var property in type.GetProperties(propertyFlags))
                {
                    if (!property.CanRead || property.GetIndexParameters().Length > 0) continue;
                    // Serialized-property style accessors on UnityEngine.Object
                    // (name, hideFlags...) are fine; members that need an
                    // Editor or a native peer may throw — skip those.
                    try { properties[property.Name] = SerializeValue(property.GetValue(targetComponent, null)); }
                    catch { /* unreadable at runtime; omitted like the Editor version's guards */ }
                }

                var fields = new Dictionary<string, object>();
                foreach (var field in type.GetFields(flags | (includePrivateFields ? BindingFlags.NonPublic : 0)))
                {
                    try { fields[field.Name] = SerializeValue(field.GetValue(targetComponent)); }
                    catch { }
                }

                var result = new Dictionary<string, object>
                {
                    ["gameObject"] = gameObjectName,
                    ["componentType"] = componentType,
                    ["componentIndex"] = componentIndex,
                    ["properties"] = properties,
                    ["fields"] = fields,
                    ["propertyCount"] = properties.Count,
                    ["hasProperties"] = properties.Count > 0
                };
                if (targetComponent is Behaviour behaviour) result["enabled"] = behaviour.enabled;
                var propertyNames = string.Join(", ", properties.Keys.Take(5));
                if (properties.Count > 5) propertyNames += $"... and {properties.Count - 5} more";
                var summary = $"{componentType} component on \"{gameObjectName}\"";
                if (matching.Count > 1) summary += $" (index {componentIndex})";
                summary += $" - {properties.Count} propert{(properties.Count != 1 ? "ies" : "y")}";
                if (properties.Count > 0) summary += $": {propertyNames}";
                result["summary"] = summary;
                return result;
            }
            catch (Exception ex)
            {
                return new { error = $"Failed to get component values: {ex.Message}" };
            }
        }

        // ----- shared helpers -----

        /// <summary>
        /// Same legacy integer ID projection as the Editor bridge's
        /// ObjectIdentity (Editor/Helpers/ObjectIdentity.cs): GetInstanceID
        /// is a compile error on Unity 6000.5+, so the EntityId low-32-bits
        /// projection is used there.
        /// </summary>
        private static int GetInstanceId(UnityEngine.Object target)
        {
#if UNITY_6000_5_OR_NEWER
            return unchecked((int)EntityId.ToULong(target.GetEntityId()));
#else
#pragma warning disable CS0618 // Still supported (warning only) in 6000.4 and earlier.
            return target.GetInstanceID();
#pragma warning restore CS0618
#endif
        }

        private static IEnumerable<GameObject> AllSceneObjects()
        {
#pragma warning disable 0618 // FindObjectsOfType is the only include-inactive API present in both 2022.3 and Unity 6.
            return GameObject.FindObjectsOfType<GameObject>(true);
#pragma warning restore 0618
        }

        internal static string GetGameObjectPath(GameObject obj)
        {
            if (obj == null) return "";
            string path = obj.name;
            Transform parent = obj.transform.parent;
            while (parent != null)
            {
                path = parent.name + "/" + path;
                parent = parent.parent;
            }
            return "/" + path;
        }

        internal static GameObject FindGameObjectByPath(string path)
        {
            if (string.IsNullOrEmpty(path)) return null;
            var trimmed = path.StartsWith("/") ? path.Substring(1) : path;
            if (string.IsNullOrEmpty(trimmed)) return null;
            var segments = trimmed.Split('/');
            for (int i = 0; i < SceneManager.sceneCount; i++)
            {
                var scene = SceneManager.GetSceneAt(i);
                if (!scene.isLoaded) continue;
                foreach (var root in scene.GetRootGameObjects())
                {
                    if (root.name != segments[0]) continue;
                    var current = root;
                    var found = true;
                    for (int depth = 1; depth < segments.Length; depth++)
                    {
                        var child = current.transform.Find(segments[depth]);
                        if (child == null) { found = false; break; }
                        current = child.gameObject;
                    }
                    if (found) return current;
                }
            }
            return null;
        }

        private static object SerializeVector3(Vector3 value) => new { x = value.x, y = value.y, z = value.z };

        private static object SerializeValue(object value)
        {
            switch (value)
            {
                case null: return null;
                case string text: return text;
                case bool flag: return flag;
                case int i: return i;
                case long l: return l;
                case float f: return f;
                case double d: return d;
                case Enum e: return e.ToString();
                case Vector2 v2: return new { x = v2.x, y = v2.y };
                case Vector3 v3: return SerializeVector3(v3);
                case Vector4 v4: return new { x = v4.x, y = v4.y, z = v4.z, w = v4.w };
                case Quaternion q: return SerializeVector3(q.eulerAngles);
                case Color c: return new { r = c.r, g = c.g, b = c.b, a = c.a };
                case UnityEngine.Object unityObject: return new { name = unityObject.name, type = unityObject.GetType().Name };
                default: return value.ToString();
            }
        }
    }
}
