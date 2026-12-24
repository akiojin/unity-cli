use crate::core::endpoint::EndpointKind;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const TOOL_NAMES: &[&str] = &[
    "addressables_analyze",
    "addressables_build",
    "addressables_manage",
    "get_animator_runtime_info",
    "get_animator_state",
    "get_timeline",
    "manage_timeline",
    "create_animator_controller",
    "create_animation_clip",
    "get_animation_curves",
    "edit_animation_curve",
    "create_sprite_atlas",
    "find_by_component",
    "get_component_values",
    "get_gameobject_details",
    "get_object_references",
    "analyze_scene_contents",
    "manage_asset_database",
    "analyze_asset_dependencies",
    "manage_asset_import_settings",
    "manage_audio_mixer",
    "create_material",
    "modify_material",
    "create_prefab",
    "get_prefab_overrides",
    "manage_prefab_overrides",
    "unpack_prefab",
    "exit_prefab_mode",
    "instantiate_prefab",
    "modify_prefab",
    "open_prefab",
    "save_prefab",
    "build_index",
    "update_index",
    "get_index_status",
    "get_compilation_state",
    "hot_reload_status",
    "hot_reload",
    "add_component",
    "set_component_field",
    "get_component_types",
    "list_components",
    "modify_component",
    "remove_component",
    "clear_console",
    "clear_logs",
    "read_console",
    "manage_layers",
    "quit_editor",
    "manage_selection",
    "manage_tags",
    "manage_tools",
    "manage_windows",
    "create_gameobject",
    "delete_gameobject",
    "find_gameobject",
    "get_hierarchy",
    "modify_gameobject",
    "add_input_action",
    "create_action_map",
    "remove_action_map",
    "remove_input_action",
    "analyze_input_actions_asset",
    "get_input_actions_state",
    "add_input_binding",
    "create_composite_binding",
    "remove_input_binding",
    "remove_all_bindings",
    "manage_control_schemes",
    "input_gamepad",
    "input_keyboard",
    "input_mouse",
    "input_touch",
    "create_input_sequence",
    "get_current_input_state",
    "execute_menu_item",
    "eval_csharp",
    "get_eval_status",
    "get_eval_stats",
    "package_manager",
    "registry_config",
    "get_editor_info",
    "get_editor_state",
    "pause_game",
    "play_game",
    "step_game",
    "stop_game",
    "profiler_get_metrics",
    "profiler_start",
    "profiler_status",
    "profiler_stop",
    "create_scene",
    "get_scene_info",
    "start_scene_bake",
    "get_scene_bake_status",
    "list_scenes",
    "load_scene",
    "save_scene",
    "analyze_screenshot",
    "capture_screenshot",
    "list_packages",
    "list_tools",
    "read",
    "find_refs",
    "search",
    "find_symbol",
    "get_symbols",
    "rename_symbol",
    "replace_symbol_body",
    "insert_before_symbol",
    "insert_after_symbol",
    "remove_symbol",
    "validate_text_edits",
    "write_csharp_file",
    "create_csharp_file",
    "apply_csharp_edits",
    "create_class",
    "get_project_setting",
    "set_project_setting",
    "get_project_settings",
    "get_package_setting",
    "set_package_setting",
    "update_project_settings",
    "get_command_stats",
    "ping",
    "refresh_assets",
    "get_test_status",
    "run_tests",
    "build_player",
    "get_build_status",
    "cancel_build",
    "click_ui_element",
    "find_ui_elements",
    "get_ui_element_state",
    "set_ui_element_value",
    "simulate_ui_input",
    "capture_video_start",
    "capture_video_status",
    "capture_video_stop",
    "reference_fetch",
    "reference_status",
    "reference_search",
    "reference_grep",
    "reference_view",
    "reference_clean",
    "reference_find_symbol",
    "reference_diff",
    "reference_resolve_symbol_at",
    "reference_embed_build",
    "reference_embed_search",
    "vfx_describe_graph",
    "vfx_list_library",
    "vfx_apply",
    "vfx_runtime",
    "vfx_settings",
    "vfx_bake_sdf",
];

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ToolExecutor {
    Local,
    Remote,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub mutating: bool,
    pub executor: ToolExecutor,
    pub params_schema: Value,
    pub response_schema: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<EndpointKind>,
}

pub fn is_known_tool(name: &str) -> bool {
    TOOL_NAMES.contains(&name)
}

pub fn get_tool_spec(name: &str) -> Option<ToolSpec> {
    if !is_known_tool(name) {
        return None;
    }

    Some(ToolSpec {
        name: to_static_name(name),
        description: tool_description(name),
        mutating: !is_read_only_tool(name),
        executor: tool_executor(name),
        params_schema: tool_params_schema(name),
        response_schema: default_response_schema(),
        target: None,
    })
}

// Mirrors RuntimeToolRegistry.DescribeBuiltins. Live Player discovery supplies
// the published descriptors and decides which tools are available.
pub fn get_player_tool_spec(name: &str) -> Option<ToolSpec> {
    let (name, description, mutating, properties, required) = match name {
        "ping" => (
            "ping",
            "Check Unity Player connectivity",
            false,
            json!({"message":{"type":"string"}}),
            json!([]),
        ),
        "list_tools" => (
            "list_tools",
            "List the tools this Player exposes",
            false,
            json!({}),
            json!([]),
        ),
        "get_logs" => (
            "get_logs",
            "Get captured runtime logs (most recent first)",
            false,
            json!({
                "count":{"type":"integer"}, "type":{"type":"string"}, "includeStackTrace":{"type":"boolean"}
            }),
            json!([]),
        ),
        "clear_logs" => (
            "clear_logs",
            "Clear captured runtime logs",
            true,
            json!({}),
            json!([]),
        ),
        "get_hierarchy" => (
            "get_hierarchy",
            "Get scene hierarchy tree",
            false,
            json!({
                "rootPath":{"type":"string"}, "includeInactive":{"type":"boolean"}, "maxDepth":{"type":"integer"},
                "includeComponents":{"type":"boolean"}, "includeTransform":{"type":"boolean"},
                "includeTags":{"type":"boolean"}, "includeLayers":{"type":"boolean"}, "nameOnly":{"type":"boolean"},
                "maxObjects":{"type":"integer"}
            }),
            json!([]),
        ),
        "find_gameobject" => (
            "find_gameobject",
            "Find GameObjects by name or criteria",
            false,
            json!({
                "name":{"type":"string"}, "tag":{"type":"string"}, "layer":{"type":"integer"}, "exactMatch":{"type":"boolean"}
            }),
            json!([]),
        ),
        "get_gameobject_details" => (
            "get_gameobject_details",
            "Get detailed GameObject info",
            false,
            json!({
                "gameObjectName":{"type":"string"}, "path":{"type":"string"}, "includeChildren":{"type":"boolean"},
                "includeComponents":{"type":"boolean"}, "includeMaterials":{"type":"boolean"}, "maxDepth":{"type":"integer"}
            }),
            json!([]),
        ),
        "get_component_values" => (
            "get_component_values",
            "Get component field values",
            false,
            json!({
                "gameObjectName":{"type":"string"}, "componentType":{"type":"string"}, "componentIndex":{"type":"integer"},
                "includePrivateFields":{"type":"boolean"}, "includeInherited":{"type":"boolean"}
            }),
            json!(["gameObjectName", "componentType"]),
        ),
        "take_screenshot" => (
            "take_screenshot",
            "Capture a screenshot of the running Player (PNG, base64)",
            false,
            json!({"superSize":{"type":"integer"}}),
            json!([]),
        ),
        "input_keyboard"
        | "input_mouse"
        | "input_touch"
        | "input_gamepad"
        | "create_input_sequence" => {
            let mut spec = get_tool_spec(name)?;
            spec.target = Some(EndpointKind::Player);
            spec.mutating = true;
            spec.params_schema = if name == "create_input_sequence" {
                input_sequence_schema(true)
            } else {
                let mut properties = spec.params_schema["properties"].clone();
                let fields = properties.as_object_mut()?;
                let actions: &[&str] = match name {
                    "input_keyboard" => &["press", "release"],
                    "input_mouse" => &["move", "scroll", "button", "click"],
                    "input_touch" => &["tap", "swipe"],
                    _ => &["button", "stick", "trigger"],
                };
                fields.retain(|key, _| {
                    matches!(
                        key.as_str(),
                        "action"
                            | "holdSeconds"
                            | "key"
                            | "button"
                            | "buttonAction"
                            | "x"
                            | "y"
                            | "absolute"
                            | "deltaX"
                            | "deltaY"
                            | "stick"
                            | "trigger"
                            | "value"
                            | "touchId"
                            | "startX"
                            | "startY"
                            | "endX"
                            | "endY"
                            | "duration"
                    )
                });
                fields.insert("action".into(), enum_string_schema(actions));
                fields.insert("mode".into(), string_schema());
                json!({"type":"object","properties":properties,"required":["action"],"additionalProperties":false})
            };
            return Some(spec);
        }
        "start_frame_trace" => (
            "start_frame_trace",
            "Record frames locally in a bounded buffer",
            true,
            json!({"mode":{"type":"string"}, "capacity":{"type":"integer"}, "budgetMs":{"type":"number"}}),
            json!(["mode"]),
        ),
        "stop_frame_trace" => (
            "stop_frame_trace",
            "Freeze the active frame trace",
            true,
            json!({}),
            json!([]),
        ),
        "get_frame_trace" => (
            "get_frame_trace",
            "Read stopped frames and statistics over an inclusive range",
            false,
            json!({
                "fromFrame":{"type":"integer"}, "toFrame":{"type":"integer"},
                "offset":{"type":"integer"}, "limit":{"type":"integer"}
            }),
            json!([]),
        ),
        "quit_player" => (
            "quit_player",
            "Quit the running Player",
            true,
            json!({}),
            json!([]),
        ),
        _ => return None,
    };
    Some(ToolSpec {
        name,
        description,
        mutating,
        executor: ToolExecutor::Remote,
        params_schema: json!({
            "type":"object", "properties":properties, "required":required, "additionalProperties":false
        }),
        response_schema: json!({}),
        target: Some(EndpointKind::Player),
    })
}

pub fn list_tool_specs() -> Vec<ToolSpec> {
    TOOL_NAMES
        .iter()
        .filter_map(|name| get_tool_spec(name))
        .collect()
}

fn to_static_name(name: &str) -> &'static str {
    TOOL_NAMES
        .iter()
        .copied()
        .find(|candidate| *candidate == name)
        .expect("known tool name must exist in catalog")
}

fn tool_description(name: &str) -> &'static str {
    match name {
        "create_prefab" => "Create a Prefab from a scene object or template; a connected Prefab instance root creates an inherited Variant",
        "get_prefab_overrides" => "List structured property, object, added/removed component overrides and apply targets for a scene Prefab instance root",
        "manage_prefab_overrides" => "Apply or revert all or individual Prefab overrides; apply requires assetPath (Variant or ancestor Prefab); use IDs from get_prefab_overrides",
        "unpack_prefab" => "Unpack a scene Prefab instance: Outermost preserves nested connections, Completely removes all connections",
        "ping" => "Check Unity Editor connectivity",
        "eval_csharp" => "Evaluate synchronous C# in the Editor; timeout does not cancel execution",
        "get_eval_status" => "Get a C# evaluation result by requestId in the current Editor domain",
        "get_eval_stats" => {
            "Get C# evaluation counters of the current Editor domain: loaded assemblies, caches and memory"
        }
        "create_scene" => "Create a new scene",
        "start_scene_bake" => {
            "Start a scene bake job for Lighting, legacy NavMesh, NavMeshSurface, or Occlusion"
        }
        "get_scene_bake_status" => {
            "Poll a bake job for progress, failure, and verified saved artifacts"
        }
        "get_timeline" => {
            "Inspect a Timeline asset or PlayableDirector, tracks, clips, and bindings"
        }
        "manage_timeline" => {
            "Create and edit Timeline AnimationTracks, bind a director, or evaluate a time"
        }
        "list_packages" => "List installed packages",
        "list_tools" => "Discover project-local tools registered in the connected Editor",
        "create_animator_controller" => {
            "Create an AnimatorController asset with parameters, states, and transitions"
        }
        "create_animation_clip" => {
            "Create an AnimationClip asset from sprite frames with frame rate and loop settings"
        }
        "get_animation_curves" => {
            "Read float curve bindings, keys, and tangent modes from an AnimationClip"
        }
        "edit_animation_curve" => {
            "Set, upsert, or remove float curve keys on a standalone AnimationClip"
        }
        "create_sprite_atlas" => "Create a SpriteAtlas asset with packables and packing settings",
        "read" => "Read a C# source file",
        "search" => "Search code by pattern",
        "get_symbols" => "Get symbols in a C# source file",
        "build_index" => "Build the local code search index",
        "update_index" => "Update the local code search index",
        "get_index_status" => "Get local code search index status",
        "find_symbol" => "Find symbol definitions",
        "find_refs" => "Find symbol references",
        "run_tests" => "Run EditMode/PlayMode tests",
        "build_player" => "Queue a standalone, Android or signed iOS player build on the Unity Editor host",
        "get_build_status" => "Get player build status, report, and artifacts",
        "cancel_build" => "Cancel a queued or running player build",
        "hot_reload_status" => "Inspect optional FastScriptReload support, preview session and verified revision",
        "hot_reload" => "Preview method-body changes during Play; explicitly recover by stopping and recompiling",
        "vfx_describe_graph" => {
            "Describe a Visual Effect Graph asset: contexts (with settings, blocks and slots), operators, exposed parameters, slot and flow links, validation + compile errors (`errors`, on by default), the last compile outcome (`compile`), and canvas layout diagnostics (`layout.overlapCount`). Large graphs describe big: narrow the payload with `include` (top-level sections to keep) and `includeSlots:false` (omit slot trees, which dominate the output)"
        }
        "vfx_list_library" => {
            "List available Visual Effect Graph descriptors (kind: block, operator, context, or parameter)"
        }
        "vfx_apply" => {
            "Apply an authoring mutation to a Visual Effect Graph asset; every op response carries a `compile` summary of the recompile it triggered. Pass autoCompile:false to skip that recompile and batch edits, then one `compile` op to flush (ops: add_block, set_block_setting, set_block_enabled, reorder_block, move_block, move_node, group_nodes, remove_group, auto_layout, compile, duplicate_block, duplicate_operator, add_context, add_operator, add_parameter, set_parameter, link_slots, set_slot_value, set_slot_space, convert_to_property, convert_to_inline, unlink_slots, set_operator_setting, add_operator_input, remove_operator_input, set_operator_operand_type, rename_operator_input, reorder_operator_input, set_context_setting, remove_block, remove_operator, remove_parameter, rename_parameter, set_parameter_category, rename_category, reorder_category, reorder_parameter, duplicate_parameter, remove_context, delete_system, set_system_name, add_custom_attribute, link_flow, unlink_flow, set_bounds, add_sticky_note, update_sticky_note, remove_sticky_note, reorder_sticky_note, set_instancing, set_initial_event_name, create_subgraph_asset, create_from_template, insert_template, designate_template)"
        }
        "vfx_runtime" => {
            "Control a VisualEffect component at runtime via its public API (ops: set_asset, set_float, set_int, set_bool, set_vector2/3/4, set_texture, set_mesh, send_event, set_initial_event_name, reinit, simulate, get_state)"
        }
        "vfx_settings" => {
            "Read or write VFX environment settings — ops: get (read all), set (write one named setting). Scope: 'project' (default — ProjectSettings/VFXManager.asset; fixedTimeStep, maxDeltaTime, maxCapacity, ...) or 'preferences' (per-machine EditorPrefs via UnityEditor.VFX.VFXViewPreference; instancingEnabled, displayExperimentalOperator, multithreadUpdateEnabled, ...)"
        }
        "vfx_bake_sdf" => {
            "Bake a Mesh asset into a Signed Distance Field Texture3D asset (programmatic SDF Bake Tool, via the public MeshToSDFBaker). Params: meshPath (source Mesh), outputPath (.asset to create), maxResolution (default 64), center/size ([x,y,z]; default = mesh bounds), signPassCount (default 1), threshold (default 0.5), sdfOffset (default 0), overwrite (default false). Requires compute shader support."
        }
        "step_game" => "Advance paused Play mode by an exact number of frames and stay paused",
        _ => "Unity CLI tool operation",
    }
}

fn tool_executor(name: &str) -> ToolExecutor {
    match name {
        "read"
        | "search"
        | "list_packages"
        | "get_symbols"
        | "build_index"
        | "update_index"
        | "get_index_status"
        | "find_symbol"
        | "find_refs"
        | "rename_symbol"
        | "replace_symbol_body"
        | "insert_before_symbol"
        | "insert_after_symbol"
        | "remove_symbol"
        | "validate_text_edits"
        | "write_csharp_file"
        | "create_csharp_file"
        | "apply_csharp_edits"
        | "create_class"
        | "reference_fetch"
        | "reference_status"
        | "reference_search"
        | "reference_grep"
        | "reference_view"
        | "reference_clean"
        | "reference_find_symbol"
        | "reference_diff"
        | "reference_resolve_symbol_at"
        | "reference_embed_build"
        | "reference_embed_search" => ToolExecutor::Local,
        _ => ToolExecutor::Remote,
    }
}

fn is_read_only_tool(name: &str) -> bool {
    matches!(
        name,
        "addressables_analyze"
            | "get_animator_runtime_info"
            | "get_animator_state"
            | "get_timeline"
            | "get_animation_curves"
            | "find_by_component"
            | "get_component_values"
            | "get_gameobject_details"
            | "get_object_references"
            | "analyze_scene_contents"
            | "get_prefab_overrides"
            | "analyze_asset_dependencies"
            | "get_compilation_state"
            | "hot_reload_status"
            | "get_component_types"
            | "list_components"
            | "read_console"
            | "find_gameobject"
            | "get_hierarchy"
            | "analyze_input_actions_asset"
            | "get_input_actions_state"
            | "get_current_input_state"
            | "get_editor_info"
            | "get_editor_state"
            | "get_eval_status"
            | "get_eval_stats"
            | "profiler_get_metrics"
            | "profiler_status"
            | "get_scene_info"
            | "get_scene_bake_status"
            | "list_scenes"
            | "analyze_screenshot"
            | "list_packages"
            | "list_tools"
            | "read"
            | "find_refs"
            | "search"
            | "find_symbol"
            | "get_symbols"
            | "get_index_status"
            | "get_project_setting"
            | "get_package_setting"
            | "get_project_settings"
            | "get_command_stats"
            | "ping"
            | "get_test_status"
            | "get_build_status"
            | "find_ui_elements"
            | "get_ui_element_state"
            | "capture_video_status"
            | "reference_status"
            | "reference_search"
            | "reference_grep"
            | "reference_view"
            | "reference_find_symbol"
            | "reference_diff"
            | "reference_resolve_symbol_at"
            | "reference_embed_search"
            | "vfx_describe_graph"
            | "vfx_list_library"
    )
}

fn tool_params_schema(name: &str) -> Value {
    match name {
        "eval_csharp" => object_schema(
            &[
                ("code", string_schema()),
                (
                    "mode",
                    json!({"type":"string", "enum":["expression", "statements"]}),
                ),
                ("requestId", string_schema()),
            ],
            &["code"],
            false,
        ),
        "get_eval_status" => {
            object_schema(&[("requestId", string_schema())], &["requestId"], false)
        }
        "get_eval_stats" => object_schema(&[("collect", json!({"type":"boolean"}))], &[], false),
        "start_scene_bake" => {
            let mut schema = object_schema(
                &[
                    (
                        "target",
                        enum_string_schema(&[
                            "lighting",
                            "navmesh-legacy",
                            "navmesh-surface",
                            "occlusion",
                        ]),
                    ),
                    (
                        "scenePath",
                        json!({"type": "string", "minLength": 1, "description": "Saved, clean, active scene under Assets; only one scene may be loaded"}),
                    ),
                    (
                        "surfacePath",
                        json!({"type": "string", "minLength": 1, "description": "GameObject hierarchy path containing NavMeshSurface; required for navmesh-surface"}),
                    ),
                ],
                &["target", "scenePath"],
                false,
            );
            schema["oneOf"] = json!([
                {"type": "object", "properties": {"target": {"enum": ["navmesh-surface"]}}, "required": ["surfacePath"]},
                {"type": "object", "properties": {"target": {"enum": ["lighting", "navmesh-legacy", "occlusion"]}}}
            ]);
            schema
        }
        "get_scene_bake_status" => object_schema(
            &[("jobId", json!({"type": "string", "minLength": 1}))],
            &["jobId"],
            false,
        ),
        "get_timeline" => with_any_of(
            object_schema(
                &[
                    ("assetPath", string_schema()),
                    ("directorPath", string_schema()),
                ],
                &[],
                false,
            ),
            vec![
                object_schema(&[], &["assetPath"], true),
                object_schema(&[], &["directorPath"], true),
            ],
        ),
        "manage_timeline" => with_one_of(
            object_schema(
                &[
                    (
                        "action",
                        enum_string_schema(&[
                            "create_asset",
                            "assign_director",
                            "create_track",
                            "delete_track",
                            "add_clip",
                            "update_clip",
                            "remove_clip",
                            "set_binding",
                            "clear_binding",
                            "evaluate",
                        ]),
                    ),
                    ("assetPath", string_schema()),
                    ("directorPath", string_schema()),
                    ("animatorPath", string_schema()),
                    (
                        "trackId",
                        json!({"type": "string", "description": "Stable GUID:localID returned by get_timeline"}),
                    ),
                    ("trackName", string_schema()),
                    ("trackType", enum_string_schema(&["AnimationTrack"])),
                    ("animationClipPath", string_schema()),
                    ("clipIndex", json!({"type": "integer", "minimum": 0})),
                    (
                        "expectedClip",
                        object_schema(
                            &[
                                ("animationClipPath", string_schema()),
                                (
                                    "start",
                                    json!({"type": "number", "minimum": 0, "maximum": 1000000}),
                                ),
                                (
                                    "duration",
                                    json!({"type": "number", "exclusiveMinimum": 0, "maximum": 1000000}),
                                ),
                            ],
                            &["animationClipPath", "start", "duration"],
                            false,
                        ),
                    ),
                    (
                        "start",
                        json!({"type": "number", "minimum": 0, "maximum": 1000000}),
                    ),
                    (
                        "duration",
                        json!({"type": "number", "exclusiveMinimum": 0, "maximum": 1000000}),
                    ),
                    (
                        "time",
                        json!({"type": "number", "minimum": 0, "maximum": 1000000}),
                    ),
                ],
                &["action"],
                false,
            ),
            [
                ("create_asset", vec!["assetPath"]),
                ("assign_director", vec!["assetPath", "directorPath"]),
                ("create_track", vec!["assetPath", "trackName"]),
                ("delete_track", vec!["assetPath", "trackId"]),
                (
                    "add_clip",
                    vec![
                        "assetPath",
                        "trackId",
                        "animationClipPath",
                        "start",
                        "duration",
                    ],
                ),
                (
                    "update_clip",
                    vec!["assetPath", "trackId", "clipIndex", "expectedClip"],
                ),
                (
                    "remove_clip",
                    vec!["assetPath", "trackId", "clipIndex", "expectedClip"],
                ),
                (
                    "set_binding",
                    vec!["directorPath", "trackId", "animatorPath"],
                ),
                ("clear_binding", vec!["directorPath", "trackId"]),
                ("evaluate", vec!["directorPath", "time"]),
            ]
            .into_iter()
            .map(|(action, required)| {
                object_schema(
                    &[("action", enum_string_schema(&[action]))],
                    &required,
                    true,
                )
            })
            .collect(),
        ),
        "ping" => object_schema(&[("message", string_schema())], &[], false),
        "create_scene" => object_schema(
            &[
                ("sceneName", string_schema()),
                ("path", string_schema()),
                ("loadScene", boolean_schema()),
                ("addToBuildSettings", boolean_schema()),
            ],
            &["sceneName"],
            false,
        ),
        "load_scene" => with_one_of(
            object_schema(
                &[
                    ("scenePath", string_schema()),
                    ("sceneName", string_schema()),
                    ("loadMode", enum_string_schema(&["Single", "Additive"])),
                ],
                &[],
                false,
            ),
            vec![
                object_schema(&[("scenePath", string_schema())], &["scenePath"], true),
                object_schema(&[("sceneName", string_schema())], &["sceneName"], true),
            ],
        ),
        "save_scene" => object_schema(
            &[("scenePath", string_schema()), ("saveAs", boolean_schema())],
            &[],
            false,
        ),
        "list_scenes" => object_schema(
            &[
                ("includeLoadedOnly", boolean_schema()),
                ("includeBuildScenesOnly", boolean_schema()),
                ("includePath", string_schema()),
            ],
            &[],
            false,
        ),
        "get_scene_info" => object_schema(
            &[
                ("scenePath", string_schema()),
                ("sceneName", string_schema()),
                ("includeGameObjects", boolean_schema()),
            ],
            &[],
            false,
        ),
        "create_gameobject" => object_schema(
            &[
                ("name", string_schema()),
                (
                    "primitiveType",
                    enum_string_schema(&["cube", "sphere", "cylinder", "capsule", "plane", "quad"]),
                ),
                ("position", vector3_schema()),
                ("rotation", vector3_schema()),
                ("scale", vector3_schema()),
                ("parentPath", string_schema()),
                ("tag", string_schema()),
                ("layer", integer_schema()),
            ],
            &[],
            false,
        ),
        "find_gameobject" => object_schema(
            &[
                ("name", string_schema()),
                ("tag", string_schema()),
                ("layer", integer_schema()),
                ("exactMatch", boolean_schema()),
            ],
            &[],
            false,
        ),
        "modify_gameobject" => object_schema(
            &[
                ("path", string_schema()),
                ("name", string_schema()),
                ("position", vector3_schema()),
                ("rotation", vector3_schema()),
                ("scale", vector3_schema()),
                ("active", boolean_schema()),
                ("tag", string_schema()),
                ("layer", integer_schema()),
                ("parentPath", string_schema()),
                ("runtime", boolean_schema()),
            ],
            &["path"],
            false,
        ),
        "delete_gameobject" => with_any_of(
            object_schema(
                &[
                    ("path", string_schema()),
                    ("paths", array_of(string_schema())),
                    ("includeChildren", boolean_schema()),
                ],
                &[],
                false,
            ),
            vec![
                object_schema(&[("path", string_schema())], &["path"], true),
                object_schema(&[("paths", array_of(string_schema()))], &["paths"], true),
            ],
        ),
        "get_hierarchy" => object_schema(
            &[
                ("rootPath", string_schema()),
                ("includeInactive", boolean_schema()),
                ("maxDepth", integer_schema()),
                ("includeComponents", boolean_schema()),
                ("includeTransform", boolean_schema()),
                ("includeTags", boolean_schema()),
                ("includeLayers", boolean_schema()),
                ("nameOnly", boolean_schema()),
                ("maxObjects", integer_schema()),
            ],
            &[],
            false,
        ),
        "read" => object_schema(
            &[
                ("path", string_schema()),
                ("startLine", integer_schema()),
                ("maxLines", integer_schema()),
            ],
            &["path"],
            false,
        ),
        "search" => object_schema(
            &[
                ("pattern", string_schema()),
                ("path", string_schema()),
                ("limit", integer_schema()),
            ],
            &["pattern"],
            false,
        ),
        "list_packages" | "list_tools" => object_schema(&[], &[], false),
        "get_symbols" => object_schema(&[("path", string_schema())], &["path"], false),
        "build_index" => object_schema(
            &[
                ("excludePackageCache", boolean_schema()),
                ("outputPath", string_schema()),
                (
                    "scope",
                    enum_string_schema(&["all", "assets", "packages", "embedded", "library"]),
                ),
            ],
            &[],
            false,
        ),
        "update_index" => object_schema(&[("paths", array_of(string_schema()))], &["paths"], false),
        "get_index_status" => object_schema(&[], &[], false),
        "find_symbol" => object_schema(
            &[
                ("name", string_schema()),
                ("kind", string_schema()),
                ("scope", string_schema()),
                ("exact", boolean_schema()),
            ],
            &["name"],
            false,
        ),
        "find_refs" => object_schema(
            &[
                ("name", string_schema()),
                ("scope", string_schema()),
                ("startAfter", string_schema()),
                ("path", string_schema()),
                ("pageSize", integer_schema()),
                ("maxBytes", integer_schema()),
                ("maxMatchesPerFile", integer_schema()),
                ("snippetContext", integer_schema()),
            ],
            &["name"],
            false,
        ),
        "rename_symbol" => object_schema(
            &[
                ("relative", string_schema()),
                ("path", string_schema()),
                ("namePath", string_schema()),
                ("newName", string_schema()),
                ("apply", boolean_schema()),
            ],
            &["namePath", "newName"],
            false,
        ),
        "replace_symbol_body" => object_schema(
            &[
                ("relative", string_schema()),
                ("path", string_schema()),
                ("namePath", string_schema()),
                ("body", string_schema()),
                ("apply", boolean_schema()),
            ],
            &["namePath", "body"],
            false,
        ),
        "insert_before_symbol" | "insert_after_symbol" => object_schema(
            &[
                ("relative", string_schema()),
                ("path", string_schema()),
                ("namePath", string_schema()),
                ("text", string_schema()),
                ("apply", boolean_schema()),
            ],
            &["namePath", "text"],
            false,
        ),
        "remove_symbol" => object_schema(
            &[
                ("relative", string_schema()),
                ("path", string_schema()),
                ("namePath", string_schema()),
                ("apply", boolean_schema()),
                ("failOnReferences", boolean_schema()),
                ("removeEmptyFile", boolean_schema()),
            ],
            &["namePath"],
            false,
        ),
        "validate_text_edits" => object_schema(
            &[
                ("relative", string_schema()),
                ("path", string_schema()),
                ("newText", string_schema()),
            ],
            &["newText"],
            false,
        ),
        "write_csharp_file" => object_schema(
            &[
                ("relative", string_schema()),
                ("path", string_schema()),
                ("newText", string_schema()),
                ("validate", boolean_schema()),
                ("apply", boolean_schema()),
                ("format", boolean_schema()),
                ("refresh", boolean_schema()),
                ("waitForCompile", boolean_schema()),
                ("updateIndex", boolean_schema()),
            ],
            &["newText"],
            false,
        ),
        "create_csharp_file" => object_schema(
            &[
                ("relative", string_schema()),
                ("path", string_schema()),
                ("text", string_schema()),
                ("overwrite", boolean_schema()),
                ("validate", boolean_schema()),
                ("apply", boolean_schema()),
                ("format", boolean_schema()),
                ("refresh", boolean_schema()),
                ("waitForCompile", boolean_schema()),
                ("updateIndex", boolean_schema()),
            ],
            &["text"],
            false,
        ),
        "apply_csharp_edits" => object_schema(
            &[
                (
                    "files",
                    array_of(object_schema(
                        &[
                            ("relative", string_schema()),
                            ("path", string_schema()),
                            ("newText", string_schema()),
                        ],
                        &["newText"],
                        false,
                    )),
                ),
                ("validate", boolean_schema()),
                ("apply", boolean_schema()),
                ("format", boolean_schema()),
                ("refresh", boolean_schema()),
                ("waitForCompile", boolean_schema()),
                ("updateIndex", boolean_schema()),
            ],
            &["files"],
            false,
        ),
        "create_class" => object_schema(
            &[
                ("name", string_schema()),
                ("namespace", string_schema()),
                ("inherits", string_schema()),
                ("folder", string_schema()),
                ("path", string_schema()),
            ],
            &["name"],
            false,
        ),
        "add_component" => object_schema(
            &[
                ("gameObjectPath", string_schema()),
                ("componentType", string_schema()),
                ("properties", any_object_schema()),
            ],
            &["gameObjectPath", "componentType"],
            false,
        ),
        "remove_component" => object_schema(
            &[
                ("gameObjectPath", string_schema()),
                ("componentType", string_schema()),
                ("componentIndex", integer_schema()),
            ],
            &["gameObjectPath", "componentType"],
            false,
        ),
        "modify_component" => object_schema(
            &[
                ("gameObjectPath", string_schema()),
                ("componentType", string_schema()),
                ("componentIndex", integer_schema()),
                ("properties", any_object_schema()),
            ],
            &["gameObjectPath", "componentType"],
            false,
        ),
        "set_component_field" => object_schema(
            &[
                ("componentType", string_schema()),
                ("fieldPath", string_schema()),
                (
                    "scope",
                    enum_string_schema(&["scene", "prefab_asset", "prefab_mode", "auto"]),
                ),
                ("gameObjectPath", string_schema()),
                ("prefabAssetPath", string_schema()),
                ("prefabObjectPath", string_schema()),
                ("serializedPropertyPath", string_schema()),
                ("valueType", string_schema()),
                ("enumValue", string_schema()),
                ("componentIndex", integer_schema()),
                ("dryRun", boolean_schema()),
                ("applyPrefabChanges", boolean_schema()),
                ("createUndo", boolean_schema()),
                ("markSceneDirty", boolean_schema()),
                ("runtime", boolean_schema()),
                ("objectReference", any_object_schema()),
                ("value", any_schema()),
            ],
            &["componentType", "fieldPath"],
            false,
        ),
        "list_components" => object_schema(
            &[
                ("gameObjectPath", string_schema()),
                ("includeProperties", boolean_schema()),
            ],
            &["gameObjectPath"],
            false,
        ),
        "get_component_types" => object_schema(
            &[
                ("category", string_schema()),
                ("search", string_schema()),
                ("onlyAddable", boolean_schema()),
            ],
            &[],
            false,
        ),
        "hot_reload_status" => object_schema(&[], &[], false),
        "hot_reload" => with_one_of(
            object_schema(
                &[
                    ("action", enum_string_schema(&["begin", "apply", "recover"])),
                    ("path", string_schema()),
                    ("source", string_schema()),
                    ("expectedRevision", string_schema()),
                    (
                        "timeoutSeconds",
                        json!({"type":"number", "minimum":1, "maximum":60}),
                    ),
                ],
                &["action"],
                false,
            ),
            vec![
                object_schema(
                    &[("action", enum_string_schema(&["begin"]))],
                    &["action", "path"],
                    true,
                ),
                object_schema(
                    &[("action", enum_string_schema(&["apply"]))],
                    &["action", "source", "expectedRevision"],
                    true,
                ),
                object_schema(
                    &[("action", enum_string_schema(&["recover"]))],
                    &["action"],
                    true,
                ),
            ],
        ),
        "get_compilation_state" => object_schema(
            &[
                ("includeMessages", boolean_schema()),
                ("maxMessages", integer_schema()),
            ],
            &[],
            false,
        ),
        "input_keyboard" => with_any_of(
            object_schema(
                &[
                    (
                        "action",
                        enum_string_schema(&["press", "release", "type", "combo"]),
                    ),
                    ("actions", array_of(any_object_schema())),
                    ("key", string_schema()),
                    ("text", string_schema()),
                    ("keys", array_of(string_schema())),
                    ("holdSeconds", number_schema()),
                ],
                &[],
                false,
            ),
            vec![
                object_schema(&[("action", string_schema())], &["action"], true),
                object_schema(
                    &[("actions", array_of(any_object_schema()))],
                    &["actions"],
                    true,
                ),
            ],
        ),
        "input_mouse" => with_any_of(
            object_schema(
                &[
                    (
                        "action",
                        enum_string_schema(&["move", "click", "drag", "scroll", "button"]),
                    ),
                    ("actions", array_of(any_object_schema())),
                    ("x", number_schema()),
                    ("y", number_schema()),
                    ("absolute", boolean_schema()),
                    ("button", string_schema()),
                    ("clickCount", integer_schema()),
                    ("buttonAction", string_schema()),
                    ("startX", number_schema()),
                    ("startY", number_schema()),
                    ("endX", number_schema()),
                    ("endY", number_schema()),
                    ("deltaX", number_schema()),
                    ("deltaY", number_schema()),
                    ("holdSeconds", number_schema()),
                ],
                &[],
                false,
            ),
            vec![
                object_schema(&[("action", string_schema())], &["action"], true),
                object_schema(
                    &[("actions", array_of(any_object_schema()))],
                    &["actions"],
                    true,
                ),
            ],
        ),
        "input_gamepad" => with_any_of(
            object_schema(
                &[
                    (
                        "action",
                        enum_string_schema(&["button", "stick", "trigger", "dpad"]),
                    ),
                    ("actions", array_of(any_object_schema())),
                    ("button", string_schema()),
                    ("buttonAction", string_schema()),
                    ("stick", string_schema()),
                    ("x", number_schema()),
                    ("y", number_schema()),
                    ("trigger", string_schema()),
                    ("value", number_schema()),
                    ("direction", string_schema()),
                    ("holdSeconds", number_schema()),
                ],
                &[],
                false,
            ),
            vec![
                object_schema(&[("action", string_schema())], &["action"], true),
                object_schema(
                    &[("actions", array_of(any_object_schema()))],
                    &["actions"],
                    true,
                ),
            ],
        ),
        "input_touch" => with_any_of(
            object_schema(
                &[
                    (
                        "action",
                        enum_string_schema(&["tap", "swipe", "pinch", "multi"]),
                    ),
                    ("actions", array_of(any_object_schema())),
                    ("x", number_schema()),
                    ("y", number_schema()),
                    ("touchId", integer_schema()),
                    ("startX", number_schema()),
                    ("startY", number_schema()),
                    ("endX", number_schema()),
                    ("endY", number_schema()),
                    ("duration", integer_schema()),
                    ("centerX", number_schema()),
                    ("centerY", number_schema()),
                    ("startDistance", number_schema()),
                    ("endDistance", number_schema()),
                    ("touches", array_of(any_object_schema())),
                    ("holdSeconds", number_schema()),
                ],
                &[],
                false,
            ),
            vec![
                object_schema(&[("action", string_schema())], &["action"], true),
                object_schema(
                    &[("actions", array_of(any_object_schema()))],
                    &["actions"],
                    true,
                ),
            ],
        ),
        "create_input_sequence" => input_sequence_schema(false),
        "get_current_input_state" => object_schema(&[], &[], false),
        "find_ui_elements" => object_schema(
            &[
                ("elementType", string_schema()),
                ("tagFilter", string_schema()),
                ("namePattern", string_schema()),
                ("includeInactive", boolean_schema()),
                ("canvasFilter", string_schema()),
                ("uiDocumentFilter", string_schema()),
                ("uiSystem", string_schema()),
            ],
            &[],
            false,
        ),
        "click_ui_element" => object_schema(
            &[
                ("elementPath", string_schema()),
                ("clickType", string_schema()),
                ("holdDuration", integer_schema()),
                ("position", vector2_schema()),
            ],
            &["elementPath"],
            false,
        ),
        "get_ui_element_state" => object_schema(
            &[
                ("elementPath", string_schema()),
                ("includeChildren", boolean_schema()),
                ("includeInteractableInfo", boolean_schema()),
            ],
            &["elementPath"],
            false,
        ),
        "set_ui_element_value" => object_schema(
            &[
                ("elementPath", string_schema()),
                ("value", any_schema()),
                ("triggerEvents", boolean_schema()),
            ],
            &["elementPath", "value"],
            false,
        ),
        "simulate_ui_input" => object_schema(
            &[
                (
                    "inputSequence",
                    array_of(object_schema(
                        &[("type", string_schema()), ("params", any_object_schema())],
                        &["type", "params"],
                        false,
                    )),
                ),
                ("waitBetween", integer_schema()),
                ("validateState", boolean_schema()),
            ],
            &["inputSequence"],
            false,
        ),
        "capture_screenshot" => object_schema(
            &[
                (
                    "captureMode",
                    enum_string_schema(&["game", "scene", "window", "explorer"]),
                ),
                ("width", integer_schema()),
                ("height", integer_schema()),
                ("includeUI", boolean_schema()),
                ("windowName", string_schema()),
                ("encodeAsBase64", boolean_schema()),
                ("explorerSettings", any_object_schema()),
                (
                    crate::tooling::os_capture::OS_FALLBACK_PARAM,
                    boolean_schema(),
                ),
            ],
            &[],
            false,
        ),
        "analyze_screenshot" => with_any_of(
            object_schema(
                &[
                    ("imagePath", string_schema()),
                    ("base64Data", string_schema()),
                    ("analysisType", string_schema()),
                ],
                &[],
                false,
            ),
            vec![
                object_schema(&[("imagePath", string_schema())], &["imagePath"], true),
                object_schema(&[("base64Data", string_schema())], &["base64Data"], true),
            ],
        ),
        "capture_video_start" => object_schema(
            &[
                ("captureMode", enum_string_schema(&["game"])),
                ("width", integer_schema()),
                ("height", integer_schema()),
                ("fps", integer_schema()),
                ("includeUI", boolean_schema()),
                ("maxDurationSec", number_schema()),
                (
                    "format",
                    enum_string_schema(&["mp4", "webm", "png_sequence"]),
                ),
            ],
            &[],
            false,
        ),
        "capture_video_stop" | "capture_video_status" => object_schema(&[], &[], false),
        "profiler_start" => object_schema(
            &[
                ("mode", enum_string_schema(&["normal", "deep"])),
                ("recordToFile", boolean_schema()),
                ("metrics", array_of(string_schema())),
                ("maxDurationSec", number_schema()),
            ],
            &[],
            false,
        ),
        "profiler_stop" => object_schema(&[("sessionId", string_schema())], &[], false),
        "profiler_status" => object_schema(&[], &[], false),
        "profiler_get_metrics" => object_schema(
            &[
                ("listAvailable", boolean_schema()),
                ("metrics", array_of(string_schema())),
            ],
            &[],
            false,
        ),
        "play_game" => object_schema(&[("delayMs", integer_schema())], &[], false),
        "pause_game" | "stop_game" => object_schema(&[], &[], false),
        "step_game" => json!({
            "type":"object",
            "properties":{"frames":{"type":"integer","minimum":1,"maximum":1000}},
            "additionalProperties":false
        }),
        "clear_console" => object_schema(
            &[
                ("clearOnPlay", boolean_schema()),
                ("clearOnRecompile", boolean_schema()),
                ("clearOnBuild", boolean_schema()),
                ("preserveWarnings", boolean_schema()),
                ("preserveErrors", boolean_schema()),
            ],
            &[],
            false,
        ),
        "read_console" => object_schema(
            &[
                ("count", integer_schema()),
                ("logTypes", array_of(string_schema())),
                ("filterText", string_schema()),
                ("includeStackTrace", boolean_schema()),
                ("format", string_schema()),
                ("sinceTimestamp", string_schema()),
                ("untilTimestamp", string_schema()),
                ("sortOrder", string_schema()),
                ("groupBy", string_schema()),
            ],
            &[],
            false,
        ),
        "quit_editor" => object_schema(&[("force", boolean_schema())], &[], false),
        "clear_logs" | "refresh_assets" | "get_editor_info" | "get_editor_state"
        | "get_command_stats" => object_schema(&[], &[], false),
        "get_project_setting" => object_schema(&[("path", string_schema())], &["path"], false),
        "set_project_setting" => object_schema(
            &[
                ("path", string_schema()),
                ("value", any_schema()),
                ("confirmChanges", boolean_schema()),
            ],
            &["path", "value", "confirmChanges"],
            false,
        ),
        "get_project_settings" => object_schema(
            &[
                ("includePlayer", boolean_schema()),
                ("includeGraphics", boolean_schema()),
                ("includeQuality", boolean_schema()),
                ("includePhysics", boolean_schema()),
                ("includePhysics2D", boolean_schema()),
                ("includeAudio", boolean_schema()),
                ("includeTime", boolean_schema()),
                ("includeInputManager", boolean_schema()),
                ("includeEditor", boolean_schema()),
                ("includeBuild", boolean_schema()),
                ("includeTags", boolean_schema()),
            ],
            &[],
            false,
        ),
        "get_package_setting" => object_schema(
            &[
                ("package", string_schema()),
                ("key", string_schema()),
                ("scope", enum_string_schema(&["project", "user"])),
            ],
            &["package", "key"],
            false,
        ),
        "set_package_setting" => object_schema(
            &[
                ("package", string_schema()),
                ("key", string_schema()),
                ("value", any_schema()),
                ("scope", enum_string_schema(&["project", "user"])),
                ("confirmChanges", boolean_schema()),
            ],
            &["package", "key", "value", "confirmChanges"],
            false,
        ),
        "update_project_settings" => object_schema(
            &[
                ("confirmChanges", boolean_schema()),
                ("player", any_object_schema()),
                ("graphics", any_object_schema()),
                ("physics", any_object_schema()),
                ("audio", any_object_schema()),
                ("time", any_object_schema()),
            ],
            &["confirmChanges"],
            false,
        ),
        "get_gameobject_details" => with_any_of(
            object_schema(
                &[
                    ("gameObjectName", string_schema()),
                    ("path", string_schema()),
                    ("includeChildren", boolean_schema()),
                    ("includeComponents", boolean_schema()),
                    ("includeMaterials", boolean_schema()),
                    ("maxDepth", integer_schema()),
                ],
                &[],
                false,
            ),
            vec![
                object_schema(
                    &[("gameObjectName", string_schema())],
                    &["gameObjectName"],
                    true,
                ),
                object_schema(&[("path", string_schema())], &["path"], true),
            ],
        ),
        "analyze_scene_contents" => object_schema(
            &[
                ("includeInactive", boolean_schema()),
                ("groupByType", boolean_schema()),
                ("includePrefabInfo", boolean_schema()),
                ("includeMemoryInfo", boolean_schema()),
            ],
            &[],
            false,
        ),
        "get_component_values" => object_schema(
            &[
                ("gameObjectName", string_schema()),
                ("componentType", string_schema()),
                ("componentIndex", integer_schema()),
                ("includePrivateFields", boolean_schema()),
                ("includeInherited", boolean_schema()),
            ],
            &["gameObjectName", "componentType"],
            false,
        ),
        "find_by_component" => object_schema(
            &[
                ("componentType", string_schema()),
                ("includeInactive", boolean_schema()),
                (
                    "searchScope",
                    enum_string_schema(&["scene", "prefabs", "all"]),
                ),
                ("matchExactType", boolean_schema()),
            ],
            &["componentType"],
            false,
        ),
        "get_object_references" => object_schema(
            &[
                ("gameObjectName", string_schema()),
                ("includeAssetReferences", boolean_schema()),
                ("includeHierarchyReferences", boolean_schema()),
                ("searchInPrefabs", boolean_schema()),
            ],
            &["gameObjectName"],
            false,
        ),
        "get_animator_state" => object_schema(
            &[
                ("gameObjectName", string_schema()),
                ("includeParameters", boolean_schema()),
                ("includeStates", boolean_schema()),
                ("includeTransitions", boolean_schema()),
                ("includeClips", boolean_schema()),
                ("layerIndex", integer_schema()),
            ],
            &["gameObjectName"],
            false,
        ),
        "get_animator_runtime_info" => object_schema(
            &[
                ("gameObjectName", string_schema()),
                ("includeIK", boolean_schema()),
                ("includeRootMotion", boolean_schema()),
                ("includeBehaviours", boolean_schema()),
            ],
            &["gameObjectName"],
            false,
        ),
        "create_animator_controller" => object_schema(
            &[
                ("controllerPath", string_schema()),
                ("overwrite", boolean_schema()),
                (
                    "parameters",
                    array_of(object_schema(
                        &[
                            ("name", string_schema()),
                            (
                                "type",
                                enum_string_schema(&["Bool", "Float", "Int", "Trigger"]),
                            ),
                            ("defaultBool", boolean_schema()),
                            ("defaultFloat", number_schema()),
                            ("defaultInt", integer_schema()),
                        ],
                        &["name", "type"],
                        false,
                    )),
                ),
                (
                    "states",
                    array_of(object_schema(
                        &[("name", string_schema()), ("motionPath", string_schema())],
                        &["name"],
                        false,
                    )),
                ),
                ("defaultState", string_schema()),
                (
                    "transitions",
                    array_of(object_schema(
                        &[
                            ("from", string_schema()),
                            ("to", string_schema()),
                            ("hasExitTime", boolean_schema()),
                            ("exitTime", number_schema()),
                            ("duration", number_schema()),
                            (
                                "conditions",
                                array_of(object_schema(
                                    &[
                                        ("parameter", string_schema()),
                                        (
                                            "mode",
                                            enum_string_schema(&[
                                                "If", "IfNot", "Greater", "Less", "Equals",
                                                "NotEqual",
                                            ]),
                                        ),
                                        ("threshold", number_schema()),
                                    ],
                                    &["parameter", "mode"],
                                    false,
                                )),
                            ),
                        ],
                        &["from", "to"],
                        false,
                    )),
                ),
            ],
            &["controllerPath"],
            false,
        ),
        "create_animation_clip" => object_schema(
            &[
                ("clipPath", string_schema()),
                ("spritePaths", array_of(string_schema())),
                ("frameRate", number_schema()),
                ("loopTime", boolean_schema()),
                ("bindingPath", string_schema()),
                ("overwrite", boolean_schema()),
            ],
            &["clipPath", "spritePaths"],
            false,
        ),
        "get_animation_curves" => object_schema(
            &[
                ("clipPath", string_schema()),
                ("binding", animation_curve_binding_schema()),
            ],
            &["clipPath"],
            false,
        ),
        "edit_animation_curve" => object_schema(
            &[
                ("clipPath", string_schema()),
                ("animationRoot", integer_schema()),
                ("binding", animation_curve_binding_schema()),
                (
                    "operation",
                    enum_string_schema(&["set", "upsert_keys", "remove_keys", "remove_curve"]),
                ),
                ("createIfMissing", boolean_schema()),
                (
                    "keys",
                    array_of(object_schema(
                        &[
                            ("time", number_schema()),
                            ("value", number_schema()),
                            ("leftTangentMode", animation_curve_tangent_mode_schema()),
                            ("rightTangentMode", animation_curve_tangent_mode_schema()),
                            ("inTangent", number_schema()),
                            ("outTangent", number_schema()),
                        ],
                        &["time", "value"],
                        false,
                    )),
                ),
                ("times", array_of(number_schema())),
            ],
            &["clipPath", "animationRoot", "binding", "operation"],
            false,
        ),
        "create_sprite_atlas" => object_schema(
            &[
                ("atlasPath", string_schema()),
                ("overwrite", boolean_schema()),
                ("packables", array_of(string_schema())),
                (
                    "packingSettings",
                    object_schema(
                        &[
                            ("padding", integer_schema()),
                            ("allowRotation", boolean_schema()),
                            ("tightPacking", boolean_schema()),
                        ],
                        &[],
                        false,
                    ),
                ),
                (
                    "textureSettings",
                    object_schema(
                        &[
                            (
                                "filterMode",
                                enum_string_schema(&["Point", "Bilinear", "Trilinear"]),
                            ),
                            ("generateMipMaps", boolean_schema()),
                        ],
                        &[],
                        false,
                    ),
                ),
            ],
            &["atlasPath"],
            false,
        ),
        "get_input_actions_state" => with_any_of(
            object_schema(
                &[
                    ("assetName", string_schema()),
                    ("assetPath", string_schema()),
                    ("includeBindings", boolean_schema()),
                    ("includeControlSchemes", boolean_schema()),
                    ("includeJsonStructure", boolean_schema()),
                ],
                &[],
                false,
            ),
            vec![
                object_schema(&[("assetName", string_schema())], &["assetName"], true),
                object_schema(&[("assetPath", string_schema())], &["assetPath"], true),
            ],
        ),
        "analyze_input_actions_asset" => object_schema(
            &[
                ("assetPath", string_schema()),
                ("includeJsonStructure", boolean_schema()),
                ("includeStatistics", boolean_schema()),
            ],
            &["assetPath"],
            false,
        ),
        "create_action_map" => object_schema(
            &[
                ("assetPath", string_schema()),
                ("mapName", string_schema()),
                ("actions", array_of(any_object_schema())),
            ],
            &["assetPath", "mapName"],
            false,
        ),
        "remove_action_map" => object_schema(
            &[("assetPath", string_schema()), ("mapName", string_schema())],
            &["assetPath", "mapName"],
            false,
        ),
        "add_input_action" => object_schema(
            &[
                ("assetPath", string_schema()),
                ("mapName", string_schema()),
                ("actionName", string_schema()),
                ("actionType", string_schema()),
            ],
            &["assetPath", "mapName", "actionName"],
            false,
        ),
        "remove_input_action" => object_schema(
            &[
                ("assetPath", string_schema()),
                ("mapName", string_schema()),
                ("actionName", string_schema()),
            ],
            &["assetPath", "mapName", "actionName"],
            false,
        ),
        "add_input_binding" => object_schema(
            &[
                ("assetPath", string_schema()),
                ("mapName", string_schema()),
                ("actionName", string_schema()),
                ("path", string_schema()),
                ("groups", string_schema()),
                ("interactions", string_schema()),
                ("processors", string_schema()),
            ],
            &["assetPath", "mapName", "actionName", "path"],
            false,
        ),
        "remove_input_binding" => with_any_of(
            object_schema(
                &[
                    ("assetPath", string_schema()),
                    ("mapName", string_schema()),
                    ("actionName", string_schema()),
                    ("bindingIndex", integer_schema()),
                    ("bindingPath", string_schema()),
                ],
                &["assetPath", "mapName", "actionName"],
                false,
            ),
            vec![
                object_schema(
                    &[("bindingIndex", integer_schema())],
                    &["bindingIndex"],
                    true,
                ),
                object_schema(&[("bindingPath", string_schema())], &["bindingPath"], true),
            ],
        ),
        "remove_all_bindings" => object_schema(
            &[
                ("assetPath", string_schema()),
                ("mapName", string_schema()),
                ("actionName", string_schema()),
            ],
            &["assetPath", "mapName", "actionName"],
            false,
        ),
        "create_composite_binding" => object_schema(
            &[
                ("assetPath", string_schema()),
                ("mapName", string_schema()),
                ("actionName", string_schema()),
                ("compositeType", string_schema()),
                ("name", string_schema()),
                ("bindings", any_object_schema()),
                ("groups", string_schema()),
            ],
            &["assetPath", "mapName", "actionName", "bindings"],
            false,
        ),
        "manage_control_schemes" => object_schema(
            &[
                ("assetPath", string_schema()),
                (
                    "operation",
                    enum_string_schema(&["add", "remove", "modify"]),
                ),
                ("schemeName", string_schema()),
                ("devices", array_of(string_schema())),
            ],
            &["assetPath", "operation"],
            false,
        ),
        "create_prefab" => with_any_of(
            object_schema(
                &[
                    ("gameObjectPath", string_schema()),
                    ("prefabPath", string_schema()),
                    ("createFromTemplate", boolean_schema()),
                    ("overwrite", boolean_schema()),
                ],
                &["prefabPath"],
                false,
            ),
            vec![
                object_schema(
                    &[
                        ("prefabPath", string_schema()),
                        ("gameObjectPath", string_schema()),
                    ],
                    &["prefabPath", "gameObjectPath"],
                    true,
                ),
                object_schema(
                    &[
                        ("prefabPath", string_schema()),
                        ("createFromTemplate", boolean_schema()),
                    ],
                    &["prefabPath", "createFromTemplate"],
                    true,
                ),
            ],
        ),
        "get_prefab_overrides" => object_schema(
            &[("gameObjectPath", string_schema())],
            &["gameObjectPath"],
            false,
        ),
        "manage_prefab_overrides" => {
            let scopes = [
                "all",
                "property",
                "object",
                "added_component",
                "removed_component",
            ];
            let schema = object_schema(
                &[
                    ("gameObjectPath", string_schema()),
                    ("action", enum_string_schema(&["apply", "revert"])),
                    ("scope", enum_string_schema(&scopes)),
                    ("assetPath", string_schema()),
                    ("instanceId", integer_schema()),
                    ("propertyPath", string_schema()),
                    ("assetComponentId", integer_schema()),
                ],
                &["gameObjectPath", "action", "scope"],
                false,
            );
            let mut variants = Vec::new();
            for action in ["apply", "revert"] {
                for scope in scopes {
                    let mut fields = vec![
                        ("gameObjectPath", string_schema()),
                        ("action", enum_string_schema(&[action])),
                        ("scope", enum_string_schema(&[scope])),
                    ];
                    if action == "apply" {
                        fields.push(("assetPath", string_schema()));
                    }
                    if scope != "all" {
                        fields.push(("instanceId", integer_schema()));
                    }
                    if scope == "property" {
                        fields.push(("propertyPath", string_schema()));
                    }
                    if scope == "removed_component" {
                        fields.push(("assetComponentId", integer_schema()));
                    }
                    let required: Vec<_> = fields.iter().map(|(name, _)| *name).collect();
                    variants.push(object_schema(&fields, &required, false));
                }
            }
            with_one_of(schema, variants)
        }
        "unpack_prefab" => object_schema(
            &[
                ("gameObjectPath", string_schema()),
                ("mode", enum_string_schema(&["Outermost", "Completely"])),
            ],
            &["gameObjectPath", "mode"],
            false,
        ),
        "modify_prefab" => object_schema(
            &[
                ("prefabPath", string_schema()),
                ("modifications", any_object_schema()),
                ("applyToInstances", boolean_schema()),
            ],
            &["prefabPath", "modifications"],
            false,
        ),
        "instantiate_prefab" => object_schema(
            &[
                ("prefabPath", string_schema()),
                ("position", vector3_schema()),
                ("rotation", vector3_schema()),
                ("parent", string_schema()),
                ("name", string_schema()),
            ],
            &["prefabPath"],
            false,
        ),
        "create_material" => object_schema(
            &[
                ("materialPath", string_schema()),
                ("shader", string_schema()),
                ("properties", any_object_schema()),
                ("copyFrom", string_schema()),
                ("overwrite", boolean_schema()),
            ],
            &["materialPath"],
            false,
        ),
        "modify_material" => object_schema(
            &[
                ("materialPath", string_schema()),
                ("properties", any_object_schema()),
                ("shader", string_schema()),
            ],
            &["materialPath"],
            false,
        ),
        "open_prefab" => object_schema(
            &[
                ("prefabPath", string_schema()),
                ("focusObject", string_schema()),
                ("isolateObject", boolean_schema()),
            ],
            &["prefabPath"],
            false,
        ),
        "exit_prefab_mode" => object_schema(&[("saveChanges", boolean_schema())], &[], false),
        "save_prefab" => object_schema(
            &[
                ("gameObjectPath", string_schema()),
                ("includeChildren", boolean_schema()),
            ],
            &[],
            false,
        ),
        "analyze_asset_dependencies" => with_one_of(
            object_schema(
                &[
                    (
                        "action",
                        enum_string_schema(&[
                            "get_dependencies",
                            "get_dependents",
                            "analyze_circular",
                            "find_unused",
                            "analyze_size_impact",
                            "validate_references",
                        ]),
                    ),
                    ("assetPath", string_schema()),
                    ("recursive", boolean_schema()),
                    ("includeBuiltIn", boolean_schema()),
                ],
                &["action"],
                false,
            ),
            vec![
                object_schema(
                    &[
                        ("action", enum_string_schema(&["get_dependencies"])),
                        ("assetPath", string_schema()),
                    ],
                    &["action", "assetPath"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["get_dependents"])),
                        ("assetPath", string_schema()),
                    ],
                    &["action", "assetPath"],
                    true,
                ),
                object_schema(
                    &[("action", enum_string_schema(&["analyze_circular"]))],
                    &["action"],
                    true,
                ),
                object_schema(
                    &[("action", enum_string_schema(&["find_unused"]))],
                    &["action"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["analyze_size_impact"])),
                        ("assetPath", string_schema()),
                    ],
                    &["action", "assetPath"],
                    true,
                ),
                object_schema(
                    &[("action", enum_string_schema(&["validate_references"]))],
                    &["action"],
                    true,
                ),
            ],
        ),
        "manage_asset_database" => with_one_of(
            object_schema(
                &[
                    (
                        "action",
                        enum_string_schema(&[
                            "find_assets",
                            "get_asset_info",
                            "create_folder",
                            "delete_asset",
                            "move_asset",
                            "copy_asset",
                            "refresh",
                            "save",
                        ]),
                    ),
                    ("filter", string_schema()),
                    ("searchInFolders", array_of(string_schema())),
                    ("assetPath", string_schema()),
                    ("folderPath", string_schema()),
                    ("fromPath", string_schema()),
                    ("toPath", string_schema()),
                ],
                &["action"],
                false,
            ),
            vec![
                object_schema(
                    &[
                        ("action", enum_string_schema(&["find_assets"])),
                        ("filter", string_schema()),
                    ],
                    &["action", "filter"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["get_asset_info"])),
                        ("assetPath", string_schema()),
                    ],
                    &["action", "assetPath"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["create_folder"])),
                        ("folderPath", string_schema()),
                    ],
                    &["action", "folderPath"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["delete_asset"])),
                        ("assetPath", string_schema()),
                    ],
                    &["action", "assetPath"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["move_asset"])),
                        ("fromPath", string_schema()),
                        ("toPath", string_schema()),
                    ],
                    &["action", "fromPath", "toPath"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["copy_asset"])),
                        ("fromPath", string_schema()),
                        ("toPath", string_schema()),
                    ],
                    &["action", "fromPath", "toPath"],
                    true,
                ),
                object_schema(
                    &[("action", enum_string_schema(&["refresh"]))],
                    &["action"],
                    true,
                ),
                object_schema(
                    &[("action", enum_string_schema(&["save"]))],
                    &["action"],
                    true,
                ),
            ],
        ),
        "manage_audio_mixer" => with_one_of(
            object_schema(
                &[
                    (
                        "action",
                        enum_string_schema(&["create", "get", "add_group", "expose_parameter"]),
                    ),
                    ("assetPath", string_schema()),
                    ("parentGroup", string_schema()),
                    ("groupPath", string_schema()),
                    ("name", string_schema()),
                    ("parameter", enum_string_schema(&["Volume"])),
                    ("parameterName", string_schema()),
                ],
                &["action", "assetPath"],
                false,
            ),
            vec![
                object_schema(
                    &[
                        ("action", enum_string_schema(&["create", "get"])),
                        ("assetPath", string_schema()),
                    ],
                    &["action", "assetPath"],
                    false,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["add_group"])),
                        ("assetPath", string_schema()),
                        ("parentGroup", string_schema()),
                        ("name", string_schema()),
                    ],
                    &["action", "assetPath", "parentGroup", "name"],
                    false,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["expose_parameter"])),
                        ("assetPath", string_schema()),
                        ("groupPath", string_schema()),
                        ("parameter", enum_string_schema(&["Volume"])),
                        ("parameterName", string_schema()),
                    ],
                    &[
                        "action",
                        "assetPath",
                        "groupPath",
                        "parameter",
                        "parameterName",
                    ],
                    false,
                ),
            ],
        ),
        "manage_asset_import_settings" => with_one_of(
            object_schema(
                &[
                    (
                        "action",
                        enum_string_schema(&["get", "modify", "apply_preset", "reimport"]),
                    ),
                    ("assetPath", string_schema()),
                    ("settings", any_object_schema()),
                    ("preset", string_schema()),
                ],
                &["action", "assetPath"],
                false,
            ),
            vec![
                object_schema(
                    &[
                        ("action", enum_string_schema(&["get"])),
                        ("assetPath", string_schema()),
                    ],
                    &["action", "assetPath"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["modify"])),
                        ("assetPath", string_schema()),
                        ("settings", any_object_schema()),
                    ],
                    &["action", "assetPath", "settings"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["apply_preset"])),
                        ("assetPath", string_schema()),
                        ("preset", string_schema()),
                    ],
                    &["action", "assetPath", "preset"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["reimport"])),
                        ("assetPath", string_schema()),
                    ],
                    &["action", "assetPath"],
                    true,
                ),
            ],
        ),
        "manage_layers" => with_one_of(
            object_schema(
                &[
                    (
                        "action",
                        enum_string_schema(&[
                            "get",
                            "add",
                            "remove",
                            "get_by_name",
                            "get_by_index",
                        ]),
                    ),
                    ("layerName", string_schema()),
                    ("layerIndex", integer_schema()),
                ],
                &["action"],
                false,
            ),
            vec![
                object_schema(
                    &[("action", enum_string_schema(&["get"]))],
                    &["action"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["add"])),
                        ("layerName", string_schema()),
                    ],
                    &["action", "layerName"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["remove"])),
                        ("layerName", string_schema()),
                    ],
                    &["action", "layerName"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["get_by_name"])),
                        ("layerName", string_schema()),
                    ],
                    &["action", "layerName"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["get_by_index"])),
                        ("layerIndex", integer_schema()),
                    ],
                    &["action", "layerIndex"],
                    true,
                ),
            ],
        ),
        "manage_selection" => with_one_of(
            object_schema(
                &[
                    (
                        "action",
                        enum_string_schema(&["get", "set", "clear", "get_details"]),
                    ),
                    ("includeDetails", boolean_schema()),
                    ("objectPaths", array_of(string_schema())),
                ],
                &["action"],
                false,
            ),
            vec![
                object_schema(
                    &[("action", enum_string_schema(&["get"]))],
                    &["action"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["set"])),
                        ("objectPaths", array_of(string_schema())),
                    ],
                    &["action", "objectPaths"],
                    true,
                ),
                object_schema(
                    &[("action", enum_string_schema(&["clear"]))],
                    &["action"],
                    true,
                ),
                object_schema(
                    &[("action", enum_string_schema(&["get_details"]))],
                    &["action"],
                    true,
                ),
            ],
        ),
        "manage_tags" => with_one_of(
            object_schema(
                &[
                    ("action", enum_string_schema(&["get", "add", "remove"])),
                    ("tagName", string_schema()),
                ],
                &["action"],
                false,
            ),
            vec![
                object_schema(
                    &[("action", enum_string_schema(&["get"]))],
                    &["action"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["add"])),
                        ("tagName", string_schema()),
                    ],
                    &["action", "tagName"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["remove"])),
                        ("tagName", string_schema()),
                    ],
                    &["action", "tagName"],
                    true,
                ),
            ],
        ),
        "manage_tools" => with_one_of(
            object_schema(
                &[
                    (
                        "action",
                        enum_string_schema(&["get", "activate", "deactivate", "refresh"]),
                    ),
                    ("category", string_schema()),
                    ("toolName", string_schema()),
                ],
                &["action"],
                false,
            ),
            vec![
                object_schema(
                    &[("action", enum_string_schema(&["get"]))],
                    &["action"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["activate"])),
                        ("toolName", string_schema()),
                    ],
                    &["action", "toolName"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["deactivate"])),
                        ("toolName", string_schema()),
                    ],
                    &["action", "toolName"],
                    true,
                ),
                object_schema(
                    &[("action", enum_string_schema(&["refresh"]))],
                    &["action"],
                    true,
                ),
            ],
        ),
        "manage_windows" => with_one_of(
            object_schema(
                &[
                    ("action", enum_string_schema(&["get", "focus", "get_state"])),
                    ("includeHidden", boolean_schema()),
                    ("windowType", string_schema()),
                ],
                &["action"],
                false,
            ),
            vec![
                object_schema(
                    &[("action", enum_string_schema(&["get"]))],
                    &["action"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["focus"])),
                        ("windowType", string_schema()),
                    ],
                    &["action", "windowType"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["get_state"])),
                        ("windowType", string_schema()),
                    ],
                    &["action", "windowType"],
                    true,
                ),
            ],
        ),
        "execute_menu_item" => with_one_of(
            object_schema(
                &[
                    (
                        "action",
                        enum_string_schema(&["execute", "get_available_menus"]),
                    ),
                    ("menuPath", string_schema()),
                    ("alias", string_schema()),
                    ("safetyCheck", boolean_schema()),
                    ("parameters", any_object_schema()),
                ],
                &[],
                false,
            ),
            vec![
                // Backward-compatible default behavior: action omitted => execute
                object_schema(
                    &[
                        ("menuPath", string_schema()),
                        ("alias", string_schema()),
                        ("safetyCheck", boolean_schema()),
                        ("parameters", any_object_schema()),
                    ],
                    &["menuPath"],
                    false,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["execute"])),
                        ("menuPath", string_schema()),
                    ],
                    &["action", "menuPath"],
                    true,
                ),
                object_schema(
                    &[("action", enum_string_schema(&["get_available_menus"]))],
                    &["action"],
                    true,
                ),
            ],
        ),
        "package_manager" => with_one_of(
            object_schema(
                &[
                    (
                        "action",
                        enum_string_schema(&[
                            "search",
                            "list",
                            "add",
                            "install",
                            "remove",
                            "uninstall",
                            "info",
                            "recommend",
                            "import",
                            "list_cached",
                            "import_cached",
                            "import_status",
                            "open_asset_store",
                            "wait_download",
                            "acquire",
                        ]),
                    ),
                    ("keyword", string_schema()),
                    ("limit", integer_schema()),
                    ("includeBuiltIn", boolean_schema()),
                    ("packageId", string_schema()),
                    ("version", string_schema()),
                    ("packageName", string_schema()),
                    ("category", string_schema()),
                    ("path", string_schema()),
                    ("cachePath", string_schema()),
                    ("nameOrId", string_schema()),
                    ("requestId", string_schema()),
                    ("interactive", boolean_schema()),
                    ("timeoutMs", integer_schema()),
                    ("downloadTimeoutMs", integer_schema()),
                ],
                &["action"],
                false,
            ),
            vec![
                object_schema(
                    &[("action", enum_string_schema(&["open_asset_store"]))],
                    &["action"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["wait_download", "acquire"])),
                        ("nameOrId", string_schema()),
                    ],
                    &["action", "nameOrId"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["import"])),
                        ("path", string_schema()),
                    ],
                    &["action", "path"],
                    true,
                ),
                object_schema(
                    &[("action", enum_string_schema(&["list_cached"]))],
                    &["action"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["import_cached"])),
                        ("nameOrId", string_schema()),
                    ],
                    &["action", "nameOrId"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["import_status"])),
                        ("requestId", string_schema()),
                    ],
                    &["action", "requestId"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["search"])),
                        ("keyword", string_schema()),
                    ],
                    &["action", "keyword"],
                    true,
                ),
                object_schema(
                    &[("action", enum_string_schema(&["list"]))],
                    &["action"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["add"])),
                        ("packageId", string_schema()),
                    ],
                    &["action", "packageId"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["install"])),
                        ("packageId", string_schema()),
                    ],
                    &["action", "packageId"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["remove"])),
                        ("packageName", string_schema()),
                    ],
                    &["action", "packageName"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["uninstall"])),
                        ("packageName", string_schema()),
                    ],
                    &["action", "packageName"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["info"])),
                        ("packageName", string_schema()),
                    ],
                    &["action", "packageName"],
                    true,
                ),
                object_schema(
                    &[("action", enum_string_schema(&["recommend"]))],
                    &["action"],
                    true,
                ),
            ],
        ),
        "registry_config" => with_one_of(
            object_schema(
                &[
                    (
                        "action",
                        enum_string_schema(&[
                            "list",
                            "add_openupm",
                            "add_nuget",
                            "remove",
                            "add_scope",
                            "recommend",
                        ]),
                    ),
                    ("scopes", array_of(string_schema())),
                    ("autoAddPopular", boolean_schema()),
                    ("registryName", string_schema()),
                    ("scope", string_schema()),
                    ("registry", string_schema()),
                ],
                &["action"],
                false,
            ),
            vec![
                object_schema(
                    &[("action", enum_string_schema(&["list"]))],
                    &["action"],
                    true,
                ),
                object_schema(
                    &[("action", enum_string_schema(&["add_openupm"]))],
                    &["action"],
                    true,
                ),
                object_schema(
                    &[("action", enum_string_schema(&["add_nuget"]))],
                    &["action"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["remove"])),
                        ("registryName", string_schema()),
                    ],
                    &["action", "registryName"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["add_scope"])),
                        ("registryName", string_schema()),
                        ("scope", string_schema()),
                    ],
                    &["action", "registryName", "scope"],
                    true,
                ),
                object_schema(
                    &[("action", enum_string_schema(&["recommend"]))],
                    &["action"],
                    true,
                ),
            ],
        ),
        "addressables_manage" => with_one_of(
            object_schema(
                &[
                    (
                        "action",
                        enum_string_schema(&[
                            "add_entry",
                            "remove_entry",
                            "set_address",
                            "add_label",
                            "remove_label",
                            "list_entries",
                            "list_groups",
                            "create_group",
                            "remove_group",
                            "move_entry",
                        ]),
                    ),
                    ("assetPath", string_schema()),
                    ("address", string_schema()),
                    ("groupName", string_schema()),
                    ("labels", array_of(string_schema())),
                    ("newAddress", string_schema()),
                    ("label", string_schema()),
                    ("pageSize", integer_schema()),
                    ("offset", integer_schema()),
                    ("targetGroupName", string_schema()),
                ],
                &["action"],
                false,
            ),
            vec![
                object_schema(
                    &[
                        ("action", enum_string_schema(&["add_entry"])),
                        ("assetPath", string_schema()),
                        ("address", string_schema()),
                        ("groupName", string_schema()),
                    ],
                    &["action", "assetPath", "address", "groupName"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["remove_entry"])),
                        ("assetPath", string_schema()),
                    ],
                    &["action", "assetPath"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["set_address"])),
                        ("assetPath", string_schema()),
                        ("newAddress", string_schema()),
                    ],
                    &["action", "assetPath", "newAddress"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["add_label"])),
                        ("assetPath", string_schema()),
                        ("label", string_schema()),
                    ],
                    &["action", "assetPath", "label"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["remove_label"])),
                        ("assetPath", string_schema()),
                        ("label", string_schema()),
                    ],
                    &["action", "assetPath", "label"],
                    true,
                ),
                object_schema(
                    &[("action", enum_string_schema(&["list_entries"]))],
                    &["action"],
                    true,
                ),
                object_schema(
                    &[("action", enum_string_schema(&["list_groups"]))],
                    &["action"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["create_group"])),
                        ("groupName", string_schema()),
                    ],
                    &["action", "groupName"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["remove_group"])),
                        ("groupName", string_schema()),
                    ],
                    &["action", "groupName"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["move_entry"])),
                        ("assetPath", string_schema()),
                        ("targetGroupName", string_schema()),
                    ],
                    &["action", "assetPath", "targetGroupName"],
                    true,
                ),
            ],
        ),
        "addressables_build" => with_one_of(
            object_schema(
                &[
                    ("action", enum_string_schema(&["build", "clean_build"])),
                    ("buildTarget", string_schema()),
                ],
                &["action"],
                false,
            ),
            vec![
                object_schema(
                    &[("action", enum_string_schema(&["build"]))],
                    &["action"],
                    true,
                ),
                object_schema(
                    &[("action", enum_string_schema(&["clean_build"]))],
                    &["action"],
                    true,
                ),
            ],
        ),
        "addressables_analyze" => with_one_of(
            object_schema(
                &[
                    (
                        "action",
                        enum_string_schema(&[
                            "analyze_duplicates",
                            "analyze_dependencies",
                            "analyze_unused",
                        ]),
                    ),
                    ("assetPath", string_schema()),
                    ("pageSize", integer_schema()),
                    ("offset", integer_schema()),
                ],
                &["action"],
                false,
            ),
            vec![
                object_schema(
                    &[("action", enum_string_schema(&["analyze_duplicates"]))],
                    &["action"],
                    true,
                ),
                object_schema(
                    &[
                        ("action", enum_string_schema(&["analyze_dependencies"])),
                        ("assetPath", string_schema()),
                    ],
                    &["action", "assetPath"],
                    true,
                ),
                object_schema(
                    &[("action", enum_string_schema(&["analyze_unused"]))],
                    &["action"],
                    true,
                ),
            ],
        ),
        "build_player" => object_schema(
            &[
                (
                    "target",
                    enum_string_schema(&["StandaloneWindows64", "StandaloneOSX", "iOS", "Android"]),
                ),
                (
                    "scenes",
                    json!({"type": "array", "items": {"type": "string"}, "minItems": 1}),
                ),
                ("outputPath", string_schema()),
                ("development", json!({"type": "boolean", "default": false})),
            ],
            &["target", "scenes", "outputPath"],
            false,
        ),
        "get_build_status" | "cancel_build" => {
            object_schema(&[("buildId", string_schema())], &["buildId"], false)
        }
        "run_tests" => object_schema(
            &[
                (
                    "testMode",
                    enum_string_schema(&["EditMode", "PlayMode", "All"]),
                ),
                ("mode", string_schema()),
                ("filter", string_schema()),
                ("category", string_schema()),
                ("namespace", string_schema()),
                ("includeDetails", boolean_schema()),
                ("exportPath", string_schema()),
            ],
            &[],
            false,
        ),
        "get_test_status" => object_schema(
            &[
                ("includeTestResults", boolean_schema()),
                ("includeFileContent", boolean_schema()),
            ],
            &[],
            false,
        ),
        "reference_fetch" => object_schema(
            &[
                ("version", string_schema()),
                ("branch", string_schema()),
                ("force", boolean_schema()),
                ("acceptLicense", boolean_schema()),
                ("projectRoot", string_schema()),
            ],
            &[],
            false,
        ),
        "reference_status" => object_schema(&[("version", string_schema())], &[], false),
        "reference_search" => object_schema(
            &[
                ("pattern", string_schema()),
                ("version", string_schema()),
                ("path", string_schema()),
                ("maxResults", integer_schema()),
                ("regex", boolean_schema()),
                ("context", integer_schema()),
                ("projectRoot", string_schema()),
            ],
            &["pattern"],
            false,
        ),
        "reference_grep" => object_schema(
            &[
                ("pattern", string_schema()),
                ("version", string_schema()),
                ("fileGlob", string_schema()),
                ("context", integer_schema()),
                ("projectRoot", string_schema()),
            ],
            &["pattern"],
            false,
        ),
        "reference_view" => object_schema(
            &[
                ("path", string_schema()),
                ("version", string_schema()),
                ("startLine", integer_schema()),
                ("maxLines", integer_schema()),
                ("projectRoot", string_schema()),
            ],
            &["path"],
            false,
        ),
        "reference_clean" => object_schema(
            &[
                ("keep", integer_schema()),
                ("version", string_schema()),
                ("dryRun", boolean_schema()),
            ],
            &[],
            false,
        ),
        "reference_find_symbol" => object_schema(
            &[
                ("name", string_schema()),
                ("kind", string_schema()),
                ("namespace", string_schema()),
                ("version", string_schema()),
                ("projectRoot", string_schema()),
            ],
            &["name"],
            false,
        ),
        "reference_diff" => object_schema(
            &[
                ("from", string_schema()),
                ("to", string_schema()),
                ("symbol", string_schema()),
                ("path", string_schema()),
                ("maxSymbols", integer_schema()),
            ],
            &["from", "to"],
            false,
        ),
        "reference_resolve_symbol_at" => object_schema(
            &[
                ("path", string_schema()),
                ("line", integer_schema()),
                ("column", integer_schema()),
                ("version", string_schema()),
                ("projectRoot", string_schema()),
            ],
            &["path", "line", "column"],
            false,
        ),
        "reference_embed_build" => object_schema(
            &[
                ("version", string_schema()),
                ("projectRoot", string_schema()),
            ],
            &[],
            false,
        ),
        "reference_embed_search" => object_schema(
            &[
                ("query", string_schema()),
                ("version", string_schema()),
                ("topK", integer_schema()),
                ("projectRoot", string_schema()),
            ],
            &["query"],
            false,
        ),
        "vfx_describe_graph" => object_schema(
            &[
                ("assetPath", string_schema()),
                ("includeErrors", boolean_schema()),
                ("includeSlots", boolean_schema()),
                ("include", array_of(string_schema())),
            ],
            &["assetPath"],
            false,
        ),
        "vfx_list_library" => object_schema(
            &[("filter", string_schema()), ("kind", string_schema())],
            &[],
            false,
        ),
        "vfx_apply" => object_schema(
            &[
                ("op", string_schema()),
                ("assetPath", string_schema()),
                ("contextType", string_schema()),
                ("contextIndex", integer_schema()),
                ("blockName", string_schema()),
                ("settings", any_object_schema()),
                ("blockIndex", integer_schema()),
                ("enabled", boolean_schema()),
                ("toContextType", string_schema()),
                ("toContextIndex", integer_schema()),
                ("operatorIndex", integer_schema()),
                ("parameterIndex", integer_schema()),
                ("index", integer_schema()),
                ("setting", string_schema()),
                ("value", any_schema()),
                ("contextName", string_schema()),
                ("linkFrom", string_schema()),
                ("fromIndex", integer_schema()),
                ("toIndex", integer_schema()),
                ("operatorName", string_schema()),
                ("parameterName", string_schema()),
                ("name", string_schema()),
                ("space", string_schema()),
                ("type", string_schema()),
                ("exposed", boolean_schema()),
                ("isOutput", boolean_schema()),
                ("tooltip", string_schema()),
                ("category", string_schema()),
                ("min", any_schema()),
                ("max", any_schema()),
                ("from", any_object_schema()),
                ("to", any_object_schema()),
                ("target", any_object_schema()),
                ("subPath", array_of(string_schema())),
                ("mode", string_schema()),
                ("center", array_of(number_schema())),
                ("size", array_of(number_schema())),
                ("padding", array_of(number_schema())),
                ("title", string_schema()),
                ("contents", string_schema()),
                ("position", array_of(number_schema())),
                ("nodes", array_of(any_object_schema())),
                ("colorTheme", integer_schema()),
                ("textSize", string_schema()),
                ("avoidNodes", boolean_schema()),
                ("autoCompile", boolean_schema()),
                ("note", any_object_schema()),
                ("capacity", integer_schema()),
                ("subgraphPath", string_schema()),
                ("kind", string_schema()),
                ("targetPath", string_schema()),
                ("template", string_schema()),
                ("attributeName", string_schema()),
                ("attributeType", string_schema()),
                ("description", string_schema()),
                ("isReadOnly", boolean_schema()),
                ("eventName", string_schema()),
                ("operandType", string_schema()),
                ("order", integer_schema()),
                ("newCategory", string_schema()),
                ("exposedName", string_schema()),
                ("valueFilter", string_schema()),
                ("duplicateShared", boolean_schema()),
                ("splitParameters", boolean_schema()),
                ("scope", string_schema()),
                ("contexts", array_of(integer_schema())),
                ("icon", string_schema()),
                ("thumbnail", string_schema()),
            ],
            // assetPath required for every op except create_subgraph_asset (whose target is its own
            // new subgraphPath). Per-op validation lives in the handler.
            &["op"],
            false,
        ),
        "vfx_runtime" => object_schema(
            &[
                ("op", string_schema()),
                ("gameObject", string_schema()),
                ("assetPath", string_schema()),
                ("name", string_schema()),
                ("value", any_schema()),
                ("eventName", string_schema()),
                ("attributes", any_schema()),
                ("deltaTime", number_schema()),
                ("steps", integer_schema()),
            ],
            &["op", "gameObject"],
            false,
        ),
        "vfx_settings" => object_schema(
            &[
                ("op", string_schema()),
                ("scope", string_schema()),
                ("setting", string_schema()),
                ("value", any_schema()),
            ],
            &["op"],
            false,
        ),
        "vfx_bake_sdf" => object_schema(
            &[
                ("meshPath", string_schema()),
                ("outputPath", string_schema()),
                ("maxResolution", integer_schema()),
                ("center", array_of(number_schema())),
                ("size", array_of(number_schema())),
                ("signPassCount", integer_schema()),
                ("threshold", number_schema()),
                ("sdfOffset", number_schema()),
                ("overwrite", boolean_schema()),
            ],
            &["meshPath", "outputPath"],
            false,
        ),
        _ => default_params_schema(),
    }
}

fn animation_curve_binding_schema() -> Value {
    object_schema(
        &[
            ("path", string_schema()),
            ("component", string_schema()),
            ("property", string_schema()),
        ],
        &["path", "component", "property"],
        false,
    )
}

fn animation_curve_tangent_mode_schema() -> Value {
    enum_string_schema(&["Linear", "Constant", "Auto", "ClampedAuto", "Free"])
}

fn default_params_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": true
    })
}

fn default_response_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": true
    })
}

fn object_schema(
    properties: &[(&str, Value)],
    required: &[&str],
    additional_allowed: bool,
) -> Value {
    let mut map = serde_json::Map::new();
    for (name, schema) in properties {
        map.insert((*name).to_string(), schema.clone());
    }

    let mut schema = json!({
        "type": "object",
        "properties": map,
        "additionalProperties": additional_allowed
    });
    if !required.is_empty() {
        schema["required"] = json!(required);
    }
    schema
}

fn string_schema() -> Value {
    json!({ "type": "string" })
}

fn boolean_schema() -> Value {
    json!({ "type": "boolean" })
}

fn integer_schema() -> Value {
    json!({ "type": "integer" })
}

fn number_schema() -> Value {
    json!({ "type": "number" })
}

fn any_schema() -> Value {
    json!({})
}

fn any_object_schema() -> Value {
    object_schema(&[], &[], true)
}

fn array_of(item_schema: Value) -> Value {
    json!({
        "type": "array",
        "items": item_schema
    })
}

fn vector2_schema() -> Value {
    object_schema(
        &[("x", number_schema()), ("y", number_schema())],
        &["x", "y"],
        false,
    )
}

fn vector3_schema() -> Value {
    object_schema(
        &[
            ("x", number_schema()),
            ("y", number_schema()),
            ("z", number_schema()),
        ],
        &["x", "y", "z"],
        false,
    )
}

fn with_one_of(mut schema: Value, variants: Vec<Value>) -> Value {
    schema["oneOf"] = Value::Array(variants);
    schema
}

fn input_sequence_schema(player: bool) -> Value {
    let required = if player {
        &["type", "params", "frameOffset"][..]
    } else {
        &["type", "params"][..]
    };
    let step = object_schema(
        &[
            ("type", string_schema()),
            ("params", any_object_schema()),
            ("frameOffset", integer_schema()),
        ],
        required,
        false,
    );
    let mut fields = vec![
        ("sequence", array_of(step)),
        (
            "operation",
            enum_string_schema(&["schedule", "status", "cancel"]),
        ),
        ("sequenceId", string_schema()),
        ("clock", enum_string_schema(&["render"])),
        (
            "mode",
            enum_string_schema(&["Step", "Replay", "Realtime Agent", "Batch"]),
        ),
    ];
    if !player {
        fields.push(("delayBetween", integer_schema()));
    }
    with_any_of(
        object_schema(&fields, &[], false),
        vec![
            object_schema(
                &[("operation", enum_string_schema(&["schedule"]))],
                &["sequence"],
                true,
            ),
            object_schema(
                &[("operation", enum_string_schema(&["status", "cancel"]))],
                &["operation", "sequenceId"],
                true,
            ),
        ],
    )
}

fn with_any_of(mut schema: Value, variants: Vec<Value>) -> Value {
    schema["anyOf"] = Value::Array(variants);
    schema
}

fn enum_string_schema(values: &[&str]) -> Value {
    json!({
        "type": "string",
        "enum": values
    })
}

#[cfg(test)]
mod tests {
    use super::{
        get_player_tool_spec, get_tool_spec, is_known_tool, list_tool_specs, ToolExecutor,
        TOOL_NAMES,
    };
    use crate::core::endpoint::EndpointKind;
    use serde_json::{json, Value};

    #[test]
    fn player_frame_trace_requires_mode_only_for_start() {
        for name in ["start_frame_trace", "stop_frame_trace", "get_frame_trace"] {
            assert!(get_tool_spec(name).is_none());
            let spec = get_player_tool_spec(name).unwrap();
            assert_eq!(spec.target, Some(EndpointKind::Player));
            assert_eq!(spec.mutating, name != "get_frame_trace");
            let required = if name == "start_frame_trace" {
                json!(["mode"])
            } else {
                json!([])
            };
            assert_eq!(spec.params_schema["required"], required);
        }
    }

    #[test]
    fn runtime_exclusive_builtins_have_player_targets_and_runtime_schemas() {
        for (name, properties, mutating) in [
            (
                "get_logs",
                json!({
                    "count":{"type":"integer"}, "type":{"type":"string"}, "includeStackTrace":{"type":"boolean"}
                }),
                false,
            ),
            (
                "take_screenshot",
                json!({"superSize":{"type":"integer"}}),
                false,
            ),
            ("quit_player", json!({}), true),
        ] {
            assert!(get_tool_spec(name).is_none());
            let tool = get_player_tool_spec(name).unwrap();
            assert_eq!(tool.target, Some(EndpointKind::Player));
            assert_eq!(tool.executor, ToolExecutor::Remote);
            assert_eq!(tool.mutating, mutating);
            assert_eq!(
                tool.params_schema,
                json!({
                    "type":"object", "properties":properties, "required":[], "additionalProperties":false
                })
            );
        }
    }

    #[test]
    fn quit_editor_exposes_optional_scene_protection_parameter() {
        let spec = get_tool_spec("quit_editor").unwrap();
        assert_eq!(spec.params_schema["properties"]["force"]["type"], "boolean");
        assert!(spec.params_schema["required"]
            .as_array()
            .is_none_or(|required| !required.contains(&json!("force"))));
    }

    #[test]
    fn hot_reload_tools_expose_explicit_preview_and_recovery_contract() {
        let status = get_tool_spec("hot_reload_status").expect("status tool exists");
        assert!(!status.mutating);
        assert_eq!(status.executor, ToolExecutor::Remote);
        assert_eq!(status.params_schema["additionalProperties"], false);
        let apply = get_tool_spec("hot_reload").expect("hot reload tool exists");
        assert!(apply.mutating);
        assert_eq!(apply.executor, ToolExecutor::Remote);
        assert_eq!(
            apply.params_schema["properties"]["action"]["enum"],
            json!(["begin", "apply", "recover"])
        );
        assert_eq!(
            apply.params_schema["properties"]["timeoutSeconds"]["maximum"],
            60
        );
        assert_eq!(apply.params_schema["oneOf"].as_array().unwrap().len(), 3);
        assert_eq!(apply.params_schema["additionalProperties"], false);
    }

    #[test]
    fn tool_catalog_keeps_manifest_parity_count() {
        assert_eq!(TOOL_NAMES.len(), 156);
    }

    #[test]
    #[cfg(unix)]
    fn all_tools_e2e_does_not_treat_disconnection_as_ready() {
        let runner = include_str!("../../scripts/e2e-all-tools.sh");
        let functions = runner
            .split("query_is_playing() {")
            .nth(1)
            .unwrap()
            .split("if ! \"${UNITY_CLI}\" system ping")
            .next()
            .unwrap();
        for wait in [
            "wait_for_play_state false",
            "wait_for_compile_idle",
            "wait_for_tests_done",
        ] {
            let script = format!("query_is_playing() {{{functions}\ninvoke_tool() {{ echo '{{\"error\":\"reloading\"}}'; }}\nsleep() {{ :; }}\n{wait}");
            let status = std::process::Command::new("bash")
                .args(["-c", &script])
                .status()
                .unwrap();
            assert!(
                !status.success(),
                "disconnected Editor was considered ready by {wait}"
            );
            let script = format!(
                "query_is_playing() {{{functions}\ninvoke_tool() {{ echo '{{\"state\":{{\"isPlaying\":false}},\"isCompiling\":false,\"isUpdating\":false,\"status\":\"completed\"}}'; }}\n{wait}"
            );
            assert!(
                std::process::Command::new("bash")
                    .args(["-c", &script])
                    .status()
                    .unwrap()
                    .success(),
                "healthy Editor was rejected by {wait}"
            );
        }
    }

    #[test]
    fn all_tools_e2e_covers_catalog_or_documents_exclusion() {
        let runner = include_str!("../../scripts/e2e-all-tools.sh");
        let exclusions_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("scripts/e2e-all-tools-exclusions.json");
        let exclusions: std::collections::BTreeMap<String, String> = serde_json::from_str(
            &std::fs::read_to_string(exclusions_path).unwrap_or_else(|_| "{}".to_owned()),
        )
        .unwrap();
        let called: std::collections::BTreeSet<_> = runner
            .lines()
            .filter_map(|line| line.trim().strip_prefix("run_tool \""))
            .filter_map(|line| line.split('"').next())
            .collect();
        let missing: Vec<_> = TOOL_NAMES
            .iter()
            .filter(|name| !called.contains(**name) && !exclusions.contains_key(**name))
            .collect();
        assert!(
            missing.is_empty(),
            "Missing E2E coverage or exclusion: {missing:?}"
        );
        for (name, reason) in exclusions {
            assert!(
                TOOL_NAMES.contains(&name.as_str()),
                "stale exclusion: {name}"
            );
            assert!(!called.contains(name.as_str()), "already exercised: {name}");
            assert!(
                !reason.trim().is_empty(),
                "missing exclusion reason: {name}"
            );
        }
    }

    #[test]
    fn baking_tools_have_explicit_target_and_polling_contracts() {
        let start = get_tool_spec("start_scene_bake").expect("bake start is registered");
        let status = get_tool_spec("get_scene_bake_status").expect("bake status is registered");
        assert!(start.mutating);
        assert!(!status.mutating);
        assert_eq!(start.executor, ToolExecutor::Remote);
        assert_eq!(status.executor, ToolExecutor::Remote);
        assert_eq!(
            start.params_schema["required"],
            json!(["target", "scenePath"])
        );
        assert_eq!(
            start.params_schema["properties"]["target"]["enum"],
            json!(["lighting", "navmesh-legacy", "navmesh-surface", "occlusion"])
        );
        assert_eq!(
            start.params_schema["properties"]["surfacePath"]["type"],
            "string"
        );
        assert_eq!(status.params_schema["required"], json!(["jobId"]));
        assert_eq!(start.params_schema["additionalProperties"], false);
        assert_eq!(status.params_schema["additionalProperties"], false);
    }

    #[test]
    fn timeline_tools_are_discoverable_with_correct_mutation_flags() {
        let specs = list_tool_specs();
        for (name, mutating) in [("get_timeline", false), ("manage_timeline", true)] {
            let spec = specs
                .iter()
                .find(|spec| spec.name == name)
                .expect("Timeline tool is registered");
            assert_eq!(spec.mutating, mutating);
            assert_eq!(spec.executor, ToolExecutor::Remote);
            assert_eq!(spec.params_schema["additionalProperties"], false);
        }
    }

    #[test]
    fn timeline_schema_exposes_actions_and_stale_clip_guard() {
        let spec = get_tool_spec("manage_timeline").expect("manage_timeline exists");
        let props = &spec.params_schema["properties"];
        assert_eq!(
            props["action"]["enum"],
            json!([
                "create_asset",
                "assign_director",
                "create_track",
                "delete_track",
                "add_clip",
                "update_clip",
                "remove_clip",
                "set_binding",
                "clear_binding",
                "evaluate"
            ])
        );
        assert_eq!(props["trackType"]["enum"], json!(["AnimationTrack"]));
        assert_eq!(
            props["expectedClip"]["required"],
            json!(["animationClipPath", "start", "duration"])
        );
        assert_eq!(props["start"]["minimum"], 0);
        assert_eq!(props["duration"]["exclusiveMinimum"], 0);
        assert_eq!(props["time"]["minimum"], 0);
        for field in ["start", "duration", "time"] {
            assert_eq!(props[field]["maximum"], 1_000_000);
        }
        for field in ["start", "duration"] {
            assert_eq!(
                props["expectedClip"]["properties"][field]["maximum"],
                1_000_000
            );
        }
    }

    #[test]
    fn known_tool_lookup_works() {
        assert!(is_known_tool("ping"));
        assert!(!is_known_tool("not_existing_tool"));
    }

    #[test]
    fn tool_specs_cover_catalog() {
        assert_eq!(list_tool_specs().len(), TOOL_NAMES.len());
    }

    #[test]
    fn tools_doc_matches_registered_catalog() {
        let docs = include_str!("../../specs/README.md");
        let runtime_tool_count = TOOL_NAMES
            .iter()
            .filter(|name| !name.starts_with("reference_"))
            .count();
        let reference_tool_count = TOOL_NAMES.len() - runtime_tool_count;

        assert!(docs.contains(&format!("Registered tool total: {}", TOOL_NAMES.len())));
        assert!(docs.contains(&format!("Runtime Tool APIs ({runtime_tool_count} tools)")));
        assert!(docs.contains(&format!("Reference Cache ({reference_tool_count} tools)")));
    }

    #[test]
    fn remote_tools_have_unity_bridge_dispatch_cases() {
        let bridge_router = include_str!(
            "../../UnityCliBridge/Packages/unity-cli-bridge/Editor/Core/BridgeCommandRouter.cs"
        );

        for name in TOOL_NAMES {
            let spec = get_tool_spec(name).expect("tool must exist");
            if spec.executor == ToolExecutor::Remote {
                assert!(
                    bridge_router.contains(&format!("[\"{name}\"]")),
                    "remote tool `{name}` is missing from BridgeCommandRouter registry"
                );
            }
        }
    }

    #[test]
    fn tool_catalog_avoids_default_params_schema_for_known_tools() {
        let fallback = json!({
            "type": "object",
            "additionalProperties": true
        });
        for name in TOOL_NAMES {
            let spec = get_tool_spec(name).expect("tool must exist");
            assert_ne!(
                spec.params_schema, fallback,
                "tool `{name}` unexpectedly uses fallback params schema"
            );
        }
    }

    #[test]
    fn ping_schema_is_strict_object() {
        let spec = get_tool_spec("ping").expect("ping must exist");
        assert!(!spec.mutating);
        assert_eq!(spec.executor, ToolExecutor::Remote);
        assert_eq!(spec.params_schema["type"], "object");
        assert_eq!(spec.params_schema["additionalProperties"], false);
    }

    #[test]
    fn vfx_describe_graph_is_read_only_and_requires_asset_path() {
        let spec = get_tool_spec("vfx_describe_graph").expect("vfx_describe_graph must exist");
        assert!(!spec.mutating);
        assert_eq!(spec.executor, ToolExecutor::Remote);
        assert_eq!(spec.params_schema["additionalProperties"], false);
        assert_eq!(spec.params_schema["required"], json!(["assetPath"]));
    }

    #[test]
    fn vfx_apply_is_mutating_and_requires_op() {
        let spec = get_tool_spec("vfx_apply").expect("vfx_apply must exist");
        assert!(spec.mutating);
        assert_eq!(spec.executor, ToolExecutor::Remote);
        assert_eq!(spec.params_schema["additionalProperties"], false);
        // assetPath is per-op (every op except create_subgraph_asset needs it; handler enforces).
        assert_eq!(spec.params_schema["required"], json!(["op"]));
    }

    #[test]
    fn vfx_runtime_is_mutating_and_requires_op_and_game_object() {
        let spec = get_tool_spec("vfx_runtime").expect("vfx_runtime must exist");
        assert!(spec.mutating);
        assert_eq!(spec.executor, ToolExecutor::Remote);
        assert_eq!(spec.params_schema["additionalProperties"], false);
        assert_eq!(spec.params_schema["required"], json!(["op", "gameObject"]));
    }

    #[test]
    fn vfx_settings_is_mutating_and_requires_op() {
        let spec = get_tool_spec("vfx_settings").expect("vfx_settings must exist");
        // The tool carries both a read-only `get` and a mutating `set` op; like vfx_runtime it is
        // marked mutating at the tool level (per-op read-only behavior is documented, not flagged).
        assert!(spec.mutating);
        assert_eq!(spec.executor, ToolExecutor::Remote);
        assert_eq!(spec.params_schema["additionalProperties"], false);
        assert_eq!(spec.params_schema["required"], json!(["op"]));
    }

    #[test]
    fn local_executor_tools_are_marked() {
        let spec = get_tool_spec("search").expect("search must exist");
        assert_eq!(spec.executor, ToolExecutor::Local);
    }

    #[test]
    fn rename_symbol_schema_is_strict_and_requires_name_path() {
        let spec = get_tool_spec("rename_symbol").expect("rename_symbol must exist");
        assert_eq!(spec.executor, ToolExecutor::Local);
        assert_eq!(spec.params_schema["additionalProperties"], false);
        assert_eq!(
            spec.params_schema["required"],
            json!(["namePath", "newName"])
        );
    }

    #[test]
    fn csharp_file_write_schemas_are_local_and_strict() {
        for name in [
            "write_csharp_file",
            "create_csharp_file",
            "apply_csharp_edits",
        ] {
            let spec = get_tool_spec(name).expect("csharp edit tool must exist");
            assert_eq!(spec.executor, ToolExecutor::Local);
            assert_eq!(spec.params_schema["additionalProperties"], false);
        }
    }

    #[test]
    fn build_index_schema_allows_output_path() {
        let spec = get_tool_spec("build_index").expect("build_index must exist");
        assert!(spec.params_schema["properties"]["outputPath"].is_object());
    }

    #[test]
    fn get_index_status_schema_is_strict_empty_object() {
        let spec = get_tool_spec("get_index_status").expect("get_index_status must exist");
        assert_eq!(spec.executor, ToolExecutor::Local);
        assert_eq!(spec.params_schema["additionalProperties"], false);
        assert!(spec.params_schema["required"].is_null());
    }

    #[test]
    fn modify_gameobject_schema_requires_path() {
        let spec = get_tool_spec("modify_gameobject").expect("modify_gameobject must exist");
        assert_eq!(spec.params_schema["additionalProperties"], false);
        assert_eq!(spec.params_schema["required"], json!(["path"]));
        assert_eq!(
            spec.params_schema["properties"]["position"]["type"],
            "object"
        );
    }

    #[test]
    fn run_tests_schema_allows_test_mode_enum() {
        let spec = get_tool_spec("run_tests").expect("run_tests must exist");
        assert_eq!(
            spec.params_schema["properties"]["testMode"]["enum"],
            json!(["EditMode", "PlayMode", "All"])
        );
    }

    #[test]
    fn build_player_schema_requires_explicit_safe_build_inputs() {
        let spec = get_tool_spec("build_player").expect("build_player must exist");
        assert!(spec.mutating);
        assert_eq!(spec.executor, ToolExecutor::Remote);
        assert_eq!(spec.params_schema["additionalProperties"], false);
        assert_eq!(
            spec.params_schema["required"],
            json!(["target", "scenes", "outputPath"])
        );
        let properties = &spec.params_schema["properties"];
        assert_eq!(
            properties["target"]["enum"],
            json!(["StandaloneWindows64", "StandaloneOSX", "iOS", "Android"])
        );
        assert_eq!(properties["scenes"]["type"], "array");
        assert_eq!(properties["scenes"]["items"]["type"], "string");
        assert_eq!(properties["scenes"]["minItems"], 1);
        assert_eq!(properties["outputPath"]["type"], "string");
        assert_eq!(properties["development"]["type"], "boolean");
        assert_eq!(properties["development"]["default"], false);
    }

    #[test]
    fn get_build_status_is_read_only_and_requires_build_id() {
        let spec = get_tool_spec("get_build_status").expect("get_build_status must exist");
        assert!(!spec.mutating);
        assert_eq!(spec.executor, ToolExecutor::Remote);
        assert_eq!(spec.params_schema["additionalProperties"], false);
        assert_eq!(spec.params_schema["required"], json!(["buildId"]));
        assert_eq!(
            spec.params_schema["properties"]["buildId"]["type"],
            "string"
        );
    }

    #[test]
    fn cancel_build_is_mutating_and_requires_build_id() {
        let spec = get_tool_spec("cancel_build").expect("cancel_build must exist");
        assert!(spec.mutating);
        assert_eq!(spec.executor, ToolExecutor::Remote);
        assert_eq!(spec.params_schema["additionalProperties"], false);
        assert_eq!(spec.params_schema["required"], json!(["buildId"]));
    }

    #[test]
    fn load_scene_schema_uses_one_of_identifier_variants() {
        let spec = get_tool_spec("load_scene").expect("load_scene must exist");
        assert_eq!(
            spec.params_schema["oneOf"].as_array().map(|v| v.len()),
            Some(2)
        );
    }

    #[test]
    fn delete_gameobject_schema_uses_any_of_targets() {
        let spec = get_tool_spec("delete_gameobject").expect("delete_gameobject must exist");
        assert_eq!(
            spec.params_schema["anyOf"].as_array().map(|v| v.len()),
            Some(2)
        );
    }

    #[test]
    fn set_component_field_schema_requires_component_and_field() {
        let spec = get_tool_spec("set_component_field").expect("set_component_field must exist");
        assert_eq!(
            spec.params_schema["required"],
            json!(["componentType", "fieldPath"])
        );
        assert_eq!(spec.params_schema["additionalProperties"], false);
    }

    #[test]
    fn input_keyboard_schema_uses_any_of_for_action_or_actions() {
        let spec = get_tool_spec("input_keyboard").expect("input_keyboard must exist");
        assert_eq!(
            spec.params_schema["anyOf"].as_array().map(|v| v.len()),
            Some(2)
        );
    }

    #[test]
    fn create_prefab_schema_allows_template_mode_without_source_object() {
        let spec = get_tool_spec("create_prefab").expect("create_prefab must exist");
        assert_eq!(spec.params_schema["required"], json!(["prefabPath"]));
        assert_eq!(
            spec.params_schema["anyOf"].as_array().map(|v| v.len()),
            Some(2)
        );
    }

    #[test]
    fn prefab_override_tools_have_strict_discoverable_schemas() {
        for name in [
            "get_prefab_overrides",
            "manage_prefab_overrides",
            "unpack_prefab",
        ] {
            let spec = get_tool_spec(name).unwrap_or_else(|| panic!("missing {name}"));
            assert_eq!(spec.params_schema["additionalProperties"], false);
        }
        let spec = get_tool_spec("manage_prefab_overrides").unwrap();
        assert_eq!(
            spec.params_schema["properties"]["action"]["enum"],
            json!(["apply", "revert"])
        );
        assert_eq!(
            spec.params_schema["properties"]["scope"]["enum"],
            json!([
                "all",
                "property",
                "object",
                "added_component",
                "removed_component"
            ])
        );
        let spec = get_tool_spec("unpack_prefab").unwrap();
        assert_eq!(
            spec.params_schema["properties"]["mode"]["enum"],
            json!(["Outermost", "Completely"])
        );
    }

    #[test]
    fn capture_video_start_schema_restricts_mode_and_format() {
        let spec = get_tool_spec("capture_video_start").expect("capture_video_start must exist");
        assert_eq!(
            spec.params_schema["properties"]["captureMode"]["enum"],
            json!(["game"])
        );
        assert_eq!(
            spec.params_schema["properties"]["format"]["enum"],
            json!(["mp4", "webm", "png_sequence"])
        );
    }

    #[test]
    fn clear_logs_schema_is_strict_empty_object() {
        let spec = get_tool_spec("clear_logs").expect("clear_logs must exist");
        assert_eq!(spec.params_schema["type"], "object");
        assert_eq!(spec.params_schema["additionalProperties"], false);
    }

    #[test]
    fn create_animator_controller_schema_is_strict_and_nested() {
        let spec =
            get_tool_spec("create_animator_controller").expect("create_animator_controller exists");
        assert_eq!(spec.params_schema["required"], json!(["controllerPath"]));
        assert_eq!(spec.params_schema["additionalProperties"], false);
        assert_eq!(
            spec.params_schema["properties"]["parameters"]["items"]["properties"]["type"]["enum"],
            json!(["Bool", "Float", "Int", "Trigger"])
        );
        assert_eq!(
            spec.params_schema["properties"]["transitions"]["items"]["properties"]["conditions"]
                ["items"]["properties"]["mode"]["enum"],
            json!(["If", "IfNot", "Greater", "Less", "Equals", "NotEqual"])
        );
    }

    #[test]
    fn create_animation_clip_schema_requires_clip_and_sprite_paths() {
        let spec = get_tool_spec("create_animation_clip").expect("create_animation_clip exists");
        assert_eq!(
            spec.params_schema["required"],
            json!(["clipPath", "spritePaths"])
        );
        assert_eq!(spec.params_schema["additionalProperties"], false);
        assert_eq!(
            spec.params_schema["properties"]["spritePaths"]["items"]["type"],
            "string"
        );
    }

    #[test]
    fn animation_curve_tools_advertise_strict_unity_contracts() {
        for (name, mutating, required) in [
            ("get_animation_curves", false, json!(["clipPath"])),
            (
                "edit_animation_curve",
                true,
                json!(["clipPath", "animationRoot", "binding", "operation"]),
            ),
        ] {
            let spec = get_tool_spec(name).expect("animation curve tool must be discoverable");
            assert_eq!(spec.mutating, mutating);
            assert_eq!(spec.executor, ToolExecutor::Remote);
            assert_eq!(spec.params_schema["required"], required);
            assert_eq!(spec.params_schema["additionalProperties"], false);
            assert_eq!(
                spec.params_schema["properties"]["binding"]["required"],
                json!(["path", "component", "property"])
            );
            assert_eq!(
                spec.params_schema["properties"]["binding"]["additionalProperties"],
                false
            );
        }
    }

    #[test]
    fn create_sprite_atlas_schema_is_strict_and_nested() {
        let spec = get_tool_spec("create_sprite_atlas").expect("create_sprite_atlas exists");
        assert_eq!(spec.params_schema["required"], json!(["atlasPath"]));
        assert_eq!(spec.params_schema["additionalProperties"], false);
        assert_eq!(
            spec.params_schema["properties"]["textureSettings"]["properties"]["filterMode"]["enum"],
            json!(["Point", "Bilinear", "Trilinear"])
        );
    }

    #[test]
    fn get_gameobject_details_schema_uses_any_of_identifiers() {
        let spec = get_tool_spec("get_gameobject_details").expect("get_gameobject_details exists");
        assert_eq!(
            spec.params_schema["anyOf"].as_array().map(|v| v.len()),
            Some(2)
        );
    }

    #[test]
    fn manage_layers_schema_requires_action_enum() {
        let spec = get_tool_spec("manage_layers").expect("manage_layers exists");
        assert_eq!(spec.params_schema["required"], json!(["action"]));
        assert_eq!(
            spec.params_schema["oneOf"].as_array().map(|v| v.len()),
            Some(5)
        );
        assert_eq!(
            spec.params_schema["properties"]["action"]["enum"],
            json!(["get", "add", "remove", "get_by_name", "get_by_index"])
        );
    }

    #[test]
    fn addressables_manage_schema_has_manage_actions() {
        let spec = get_tool_spec("addressables_manage").expect("addressables_manage exists");
        assert_eq!(
            spec.params_schema["oneOf"].as_array().map(|v| v.len()),
            Some(10)
        );
        assert_eq!(
            spec.params_schema["properties"]["action"]["enum"],
            json!([
                "add_entry",
                "remove_entry",
                "set_address",
                "add_label",
                "remove_label",
                "list_entries",
                "list_groups",
                "create_group",
                "remove_group",
                "move_entry"
            ])
        );
    }

    #[test]
    fn package_manager_schema_has_required_action() {
        let spec = get_tool_spec("package_manager").expect("package_manager exists");
        assert_eq!(spec.params_schema["required"], json!(["action"]));
        assert_eq!(spec.params_schema["additionalProperties"], false);
        assert_eq!(
            spec.params_schema["oneOf"].as_array().map(|v| v.len()),
            Some(14)
        );
    }

    #[test]
    fn analyze_asset_dependencies_schema_has_expected_actions() {
        let spec =
            get_tool_spec("analyze_asset_dependencies").expect("analyze_asset_dependencies exists");
        assert_eq!(spec.params_schema["required"], json!(["action"]));
        assert_eq!(
            spec.params_schema["oneOf"].as_array().map(|v| v.len()),
            Some(6)
        );
        assert_eq!(
            spec.params_schema["properties"]["action"]["enum"],
            json!([
                "get_dependencies",
                "get_dependents",
                "analyze_circular",
                "find_unused",
                "analyze_size_impact",
                "validate_references"
            ])
        );
    }

    #[test]
    fn addressables_analyze_schema_uses_action_specific_variants() {
        let spec = get_tool_spec("addressables_analyze").expect("addressables_analyze exists");
        assert_eq!(
            spec.params_schema["oneOf"].as_array().map(|v| v.len()),
            Some(3)
        );
        assert_eq!(
            spec.params_schema["properties"]["action"]["enum"],
            json!([
                "analyze_duplicates",
                "analyze_dependencies",
                "analyze_unused"
            ])
        );
    }

    #[test]
    fn manage_asset_database_schema_uses_action_specific_variants() {
        let spec = get_tool_spec("manage_asset_database").expect("manage_asset_database exists");
        assert_eq!(
            spec.params_schema["oneOf"].as_array().map(|v| v.len()),
            Some(8)
        );
    }

    #[test]
    fn execute_menu_item_schema_supports_default_and_action_variants() {
        let spec = get_tool_spec("execute_menu_item").expect("execute_menu_item exists");
        assert!(spec.params_schema.get("required").is_none());
        assert_eq!(
            spec.params_schema["oneOf"].as_array().map(|v| v.len()),
            Some(3)
        );
        assert_eq!(
            spec.params_schema["properties"]["action"]["enum"],
            json!(["execute", "get_available_menus"])
        );
    }

    #[test]
    fn action_enum_schemas_use_composite_variants() {
        for name in TOOL_NAMES {
            let spec = get_tool_spec(name).expect("tool must exist");
            let has_action_enum = spec
                .params_schema
                .get("properties")
                .and_then(Value::as_object)
                .and_then(|props| props.get("action"))
                .and_then(|action_schema| action_schema.get("enum"))
                .and_then(Value::as_array)
                .is_some();
            if has_action_enum {
                let has_one_of = spec.params_schema.get("oneOf").is_some();
                let has_any_of = spec.params_schema.get("anyOf").is_some();
                assert!(
                    has_one_of || has_any_of,
                    "tool `{name}` has action enum but missing oneOf/anyOf variants"
                );
            }
        }
    }
}
