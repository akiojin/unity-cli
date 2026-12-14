//! Owned tool descriptors shared by CLI discovery and MCP tools/list.

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;

use crate::config::RuntimeConfig;
use crate::core::endpoint::EndpointKind;
use crate::tool_catalog::{get_player_tool_spec, list_tool_specs, ToolExecutor, ToolSpec};
use crate::tool_index::{category_slug, filter_tools, player_tool_category, ToolListFilter};
use crate::transport::{UnityClient, UnityCommandError};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ToolSource {
    Builtin,
    Custom,
}

/// The discovery wire contract. `params_schema` is the JSON Schema for the
/// argument object (MCP calls it `inputSchema`). Names and descriptions are
/// owned because Editor tools are only known after a domain load.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredTool {
    pub name: String,
    pub description: String,
    pub mutating: bool,
    pub executor: ToolExecutor,
    pub params_schema: Value,
    pub response_schema: Value,
    pub source: ToolSource,
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub target: Option<EndpointKind>,
}

impl From<ToolSpec> for DiscoveredTool {
    fn from(spec: ToolSpec) -> Self {
        Self {
            name: spec.name.to_owned(),
            description: spec.description.to_owned(),
            mutating: spec.mutating,
            executor: spec.executor,
            params_schema: spec.params_schema,
            response_schema: spec.response_schema,
            source: ToolSource::Builtin,
            target: spec.target,
        }
    }
}

/// Offline catalog. Connected discovery extends this with the selected
/// Editor's custom descriptors; builtins always retain their definitions.
pub fn builtin_tool_specs() -> Vec<DiscoveredTool> {
    list_tool_specs().into_iter().map(Into::into).collect()
}

/// Issue #577 §4.6: for a Player endpoint the endpoint's own `list_tools`
/// result is authoritative — builtin (Editor) tools are NOT merged in, so
/// the CLI never advertises commands a Player cannot run. `eval_csharp`
/// is rejected for Players with `EVAL_NOT_SUPPORTED_IN_PLAYER` (see
/// [`ensure_tool_allowed_for_kind`]).
pub async fn discover_tool_specs_for_kind(
    config: &RuntimeConfig,
    kind: EndpointKind,
) -> Result<Vec<DiscoveredTool>> {
    let mut client = UnityClient::connect(config).await?;
    discover_on_client(&mut client, kind).await
}

pub(crate) async fn discover_on_client(
    client: &mut UnityClient,
    kind: EndpointKind,
) -> Result<Vec<DiscoveredTool>> {
    if kind == EndpointKind::Player {
        check_player_ping(&client.call_tool("ping", json!({})).await?)?;
    }
    let result = match client.call_tool("list_tools", json!({})).await {
        Ok(value) => value,
        Err(error)
            if error
                .downcast_ref::<UnityCommandError>()
                .is_some_and(|failure| failure.response["code"] == "UNKNOWN_COMMAND") =>
        {
            // A Player without list_tools has no authoritative catalog;
            // falling back to Editor builtins would advertise dead tools.
            if kind == EndpointKind::Player {
                return Ok(Vec::new());
            }
            return Ok(builtin_tool_specs());
        }
        Err(error) => return Err(error),
    };
    let custom = result
        .get("tools")
        .filter(|tools| tools.is_array())
        .ok_or_else(|| anyhow!("Invalid list_tools response: expected a tools array"))?;
    let custom: Vec<DiscoveredTool> = serde_json::from_value(custom.clone())
        .context("Invalid custom tool descriptor from list_tools")?;
    if kind == EndpointKind::Player {
        return merge_player_tool_specs(custom);
    }
    merge_tool_specs(custom)
}

pub(crate) fn check_player_ping(value: &Value) -> Result<()> {
    if value["endpointKind"] != "player" {
        bail!("Expected ping from a Player endpoint (endpointKind=player)");
    }
    Ok(())
}

/// Guard for tool calls: `eval_csharp` must never reach a Player.
pub fn ensure_tool_allowed_for_kind(tool_name: &str, kind: EndpointKind) -> Result<()> {
    if kind == EndpointKind::Player && tool_name == "eval_csharp" {
        bail!("EVAL_NOT_SUPPORTED_IN_PLAYER: eval_csharp is not available in a built Player")
    }
    Ok(())
}

fn merge_player_tool_specs(mut tools: Vec<DiscoveredTool>) -> Result<Vec<DiscoveredTool>> {
    let mut names: HashSet<String> = HashSet::new();
    tools.sort_by(|a, b| a.name.cmp(&b.name));
    for tool in &mut tools {
        if !valid_tool_name(&tool.name) || tool.executor != ToolExecutor::Remote {
            bail!("Invalid player tool descriptor: {}", tool.name);
        }
        if tool.name == "eval_csharp" {
            bail!("Invalid player tool descriptor: eval_csharp must not be exposed by a Player");
        }
        if tool.source == ToolSource::Builtin && get_player_tool_spec(&tool.name).is_none() {
            bail!(
                "Invalid player tool descriptor: {} is not in the runtime minimum set",
                tool.name
            );
        }
        if !names.insert(tool.name.to_ascii_lowercase()) {
            bail!(
                "Player tool name conflicts with another tool: {}",
                tool.name
            );
        }
        tool.target = Some(EndpointKind::Player);
    }
    Ok(tools)
}

fn merge_tool_specs(mut custom: Vec<DiscoveredTool>) -> Result<Vec<DiscoveredTool>> {
    let mut tools = builtin_tool_specs();
    let mut names: HashSet<String> = tools
        .iter()
        .map(|tool| tool.name.to_ascii_lowercase())
        .collect();
    custom.sort_by(|a, b| a.name.cmp(&b.name));
    for tool in custom {
        if !valid_tool_name(&tool.name)
            || tool.source != ToolSource::Custom
            || tool.executor != ToolExecutor::Remote
            || tool.params_schema["type"] != "object"
        {
            bail!("Invalid custom tool descriptor: {}", tool.name);
        }
        if !names.insert(tool.name.to_ascii_lowercase()) {
            bail!(
                "Custom tool name conflicts with another tool: {}",
                tool.name
            );
        }
        tools.push(tool);
    }
    Ok(tools)
}

fn valid_tool_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    matches!(bytes.next(), Some(b'a'..=b'z'))
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// Apply the same filtering/pagination after merging both sources. The
/// `custom` category selects project tools; existing categories retain their
/// meaning and builtin order. Compact output still uses the short summaries.
pub fn filter_discovered_tools(
    tools: Vec<DiscoveredTool>,
    filter: &ToolListFilter<'_>,
) -> Result<Vec<DiscoveredTool>, String> {
    let custom_only = filter
        .category
        .is_some_and(|value| category_slug(value) == "custom");
    let builtins = filter_tools(&ToolListFilter {
        category: if custom_only { None } else { filter.category },
        query: filter.query,
        ..Default::default()
    })
    .map_err(|message| format!("{message}, custom"))?;
    let query = filter.query.map(str::to_ascii_lowercase);
    Ok(tools
        .into_iter()
        .filter(|tool| match tool.source {
            ToolSource::Builtin if tool.target == Some(EndpointKind::Player) => {
                !custom_only
                    && filter.category.is_none_or(|category| {
                        player_tool_category(&tool.name).is_some_and(|heading| {
                            category_slug(heading) == category_slug(category)
                        })
                    })
                    && query.as_ref().is_none_or(|query| {
                        tool.name.contains(query)
                            || tool.description.to_ascii_lowercase().contains(query)
                    })
            }
            ToolSource::Builtin => {
                !custom_only && builtins.iter().any(|entry| entry.name == tool.name)
            }
            ToolSource::Custom => {
                (filter.category.is_none() || custom_only)
                    && query.as_ref().is_none_or(|query| {
                        tool.name.contains(query)
                            || tool.description.to_ascii_lowercase().contains(query)
                    })
            }
        })
        .skip(filter.offset)
        .take(filter.limit.unwrap_or(usize::MAX))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn builtin_descriptors_keep_schemas_and_mark_their_source() {
        let tools = builtin_tool_specs();
        assert_eq!(tools.len(), crate::tool_catalog::TOOL_NAMES.len());
        let ping = tools.iter().find(|tool| tool.name == "ping").unwrap();
        let value = serde_json::to_value(ping).unwrap();
        assert_eq!(value["source"], "builtin");
        assert_eq!(value["executor"], "remote");
        assert_eq!(value["params_schema"]["type"], "object");
        assert!(!ping.mutating);
    }

    #[test]
    fn custom_descriptor_roundtrips_owned_names_and_schema() {
        let value = json!({
            "name": "spawn_light", "description": "Create a light",
            "source": "custom", "executor": "remote", "mutating": true,
            "params_schema": {"type":"object", "properties":{"name":{"type":"string"}}, "required":["name"]},
            "response_schema": {"type":"object"}
        });
        let tool: DiscoveredTool = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(tool.source, ToolSource::Custom);
        assert_eq!(serde_json::to_value(tool).unwrap(), value);
    }

    #[test]
    fn bridge_reserved_names_match_the_cli_catalog_including_local_tools() {
        let source = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/UnityCliBridge/Packages/unity-cli-bridge/Editor/Tools/BuiltinToolNames.cs"
        ))
        .expect("generate the Bridge reservation list with scripts/generate-builtin-tool-names.py");
        let names: Vec<_> = source
            .lines()
            .filter_map(|line| {
                line.trim()
                    .strip_prefix('"')
                    .and_then(|line| line.strip_suffix("\","))
            })
            .collect();
        assert_eq!(
            names,
            crate::tool_catalog::TOOL_NAMES,
            "run scripts/generate-builtin-tool-names.py after changing TOOL_NAMES"
        );
    }

    #[test]
    fn player_catalog_is_authoritative_and_excludes_editor_builtins() {
        let custom = vec![DiscoveredTool {
            name: "npc_talk".into(),
            description: "Talk to an NPC".into(),
            mutating: false,
            executor: ToolExecutor::Remote,
            params_schema: json!({"type":"object", "properties":{}}),
            response_schema: json!({}),
            source: ToolSource::Custom,
            target: None,
        }];
        let tools = merge_player_tool_specs(custom).unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].name, "npc_talk");
    }

    #[test]
    fn player_catalog_rejects_eval_and_non_minimum_builtins() {
        let eval = vec![DiscoveredTool {
            name: "eval_csharp".into(),
            description: "eval".into(),
            mutating: true,
            executor: ToolExecutor::Remote,
            params_schema: json!({"type":"object"}),
            response_schema: json!({}),
            source: ToolSource::Custom,
            target: None,
        }];
        assert!(merge_player_tool_specs(eval).is_err());
        assert!(ensure_tool_allowed_for_kind(
            "eval_csharp",
            crate::core::endpoint::EndpointKind::Player
        )
        .unwrap_err()
        .to_string()
        .contains("EVAL_NOT_SUPPORTED_IN_PLAYER"));
        assert!(ensure_tool_allowed_for_kind(
            "eval_csharp",
            crate::core::endpoint::EndpointKind::Editor
        )
        .is_ok());
    }

    #[test]
    fn list_tools_is_a_read_only_remote_builtin() {
        let tool = crate::tool_catalog::get_tool_spec("list_tools")
            .expect("discovery protocol is a builtin");
        assert!(!tool.mutating);
        assert_eq!(tool.executor, ToolExecutor::Remote);
        assert_eq!(
            tool.params_schema,
            json!({"type":"object", "properties":{}, "additionalProperties":false})
        );
    }
}
