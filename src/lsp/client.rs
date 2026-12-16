use std::collections::BTreeMap;
use std::env;
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use serde_json::{json, Value};

use super::{normalize_rel_or_abs_path, normalize_rel_path};
use crate::lsp_manager;
use crate::lspd;

const MAX_HEADER_BYTES: usize = 16 * 1024;
const DEFAULT_TIMEOUT_MS: u64 = 60_000;
const DEFAULT_AUTO_TIMEOUT_MS: u64 = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LspMode {
    Off,
    Auto,
    Required,
}

#[derive(Debug)]
struct LspCommand {
    program: String,
    args: Vec<String>,
}

struct CachedSession {
    project_root: PathBuf,
    session: LspSession,
}

fn session_cache() -> &'static Mutex<Option<CachedSession>> {
    static CACHE: OnceLock<Mutex<Option<CachedSession>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

pub fn maybe_execute(
    tool_name: &str,
    params: &Value,
    project_root: &Path,
) -> Option<Result<Value>> {
    if !matches!(
        tool_name,
        "get_symbols"
            | "find_symbol"
            | "find_refs"
            | "build_index"
            | "rename_symbol"
            | "replace_symbol_body"
            | "insert_before_symbol"
            | "insert_after_symbol"
            | "remove_symbol"
            | "validate_text_edits"
            | "write_csharp_file"
            | "create_csharp_file"
            | "apply_csharp_edits"
    ) {
        return None;
    }

    // Only symbol search defaults to `auto` (see `route_search`); write tools
    // keep their direct-session default unless a mode is set explicitly.
    if !lsp_mode_is_set() {
        return None;
    }
    let mode = lsp_mode();
    if mode == LspMode::Off {
        return None;
    }

    let result = execute_via_daemon(tool_name, params, project_root);
    match (mode, result) {
        (_, Ok(value)) => Some(Ok(value)),
        (LspMode::Required, Err(error)) => Some(Err(error)),
        (LspMode::Auto, Err(error))
            if applies_edit(tool_name, params) && !error.is::<lspd::NotSent>() =>
        {
            Some(Err(error))
        }
        (LspMode::Auto, Err(_)) => None,
        (LspMode::Off, _) => None,
    }
}

/// Why a symbol search was answered by the local regex index instead of the LSP.
#[derive(Debug, Clone)]
pub struct LspFallback {
    pub reason: &'static str,
    pub detail: String,
}

impl LspFallback {
    fn new(reason: &'static str, detail: impl Into<String>) -> Self {
        Self {
            reason,
            detail: detail.into(),
        }
    }

    /// Marks an index-backed response so callers can tell the LSP was not used.
    pub fn annotate(&self, value: &mut Value) {
        if let Some(map) = value.as_object_mut() {
            map.insert("backend".to_string(), json!("index"));
            map.insert("fallbackReason".to_string(), json!(self.reason));
            map.insert("fallbackDetail".to_string(), json!(self.detail));
        }
    }
}

pub enum SearchRoute {
    Lsp(Result<Value>),
    Index(LspFallback),
}

/// Routes the read-only symbol search tools. `auto` (the default) prefers the
/// LSP but never waits longer than `UNITY_CLI_LSP_AUTO_TIMEOUT_MS`, and never
/// blocks on the first LSP download.
pub fn route_search(tool_name: &str, params: &Value, project_root: &Path) -> SearchRoute {
    match lsp_mode() {
        LspMode::Off => SearchRoute::Index(LspFallback::new(
            "lsp_disabled",
            "UNITY_CLI_LSP_MODE=off selects the local symbol index",
        )),
        LspMode::Required => SearchRoute::Lsp(execute_via_daemon(tool_name, params, project_root)),
        LspMode::Auto => match execute_auto(tool_name, params, project_root) {
            Ok(value) => SearchRoute::Lsp(Ok(value)),
            Err(fallback) => SearchRoute::Index(fallback),
        },
    }
}

fn execute_auto(
    tool_name: &str,
    params: &Value,
    project_root: &Path,
) -> std::result::Result<Value, LspFallback> {
    let installed = lsp_manager::binary_path()
        .map(|path| path.exists())
        .unwrap_or(false);
    if !installed {
        let detail = match request_background_install() {
            Ok(()) => "C# LSP is not installed yet; installing it in the background".to_string(),
            Err(error) => {
                format!("C# LSP is not installed and the background install failed: {error:#}")
            }
        };
        return Err(LspFallback::new("lsp_not_installed", format!("{detail}. Run `unity-cli lsp doctor` to check progress or failures; run `unity-cli lsp install` and retry the original tool")));
    }

    let tool_name = tool_name.to_string();
    let params = params.clone();
    let project_root = project_root.to_path_buf();
    run_with_timeout(auto_timeout(), move || {
        execute_via_daemon(&tool_name, &params, &project_root)
    })
}

fn run_with_timeout<F>(timeout: Duration, call: F) -> std::result::Result<Value, LspFallback>
where
    F: FnOnce() -> Result<Value> + Send + 'static,
{
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let _ = sender.send(call());
    });
    match receiver.recv_timeout(timeout) {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => Err(LspFallback::new("lsp_unavailable", format!("{error:#}"))),
        Err(mpsc::RecvTimeoutError::Timeout) => Err(LspFallback::new(
            "lsp_timeout",
            format!(
                "LSP did not answer within {}ms (UNITY_CLI_LSP_AUTO_TIMEOUT_MS); it keeps warming up in lspd",
                timeout.as_millis()
            ),
        )),
        Err(mpsc::RecvTimeoutError::Disconnected) => Err(LspFallback::new(
            "lsp_unavailable",
            "LSP worker ended without a response",
        )),
    }
}

fn auto_timeout() -> Duration {
    let millis = env::var("UNITY_CLI_LSP_AUTO_TIMEOUT_MS")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(DEFAULT_AUTO_TIMEOUT_MS);
    Duration::from_millis(millis)
}

fn auto_install_marker() -> Result<PathBuf> {
    lsp_manager::auto_install_marker()
}

/// Starts `unity-cli lsp install` detached so the download survives this
/// short-lived CLI process. A marker keeps concurrent calls from racing on the
/// same download file.
fn request_background_install() -> Result<()> {
    request_background_install_with(spawn_background_install)
}

fn request_background_install_with(spawn: impl FnOnce() -> Result<()>) -> Result<()> {
    let marker = auto_install_marker()?;
    let marker_age = fs_modified_age(&marker);
    let fresh = marker_age.is_some_and(|age| age < lsp_manager::AUTO_INSTALL_MARKER_TTL);
    if fresh {
        return Ok(());
    }
    if let Some(parent) = marker.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create {}", parent.display()))?;
    }
    if marker_age.is_some() {
        let _ = std::fs::remove_file(&marker);
    }
    // Atomically claim this download: simultaneous first calls must not write
    // the same temporary binary. A stale request can be retried after the TTL.
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&marker)
    {
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => return Ok(()),
        Err(error) => {
            return Err(error).with_context(|| format!("Failed to write {}", marker.display()))
        }
    }
    if let Err(error) = spawn() {
        let _ = lsp_manager::finish_lsp_install(Some(&error));
        return Err(error);
    }
    Ok(())
}

fn fs_modified_age(path: &Path) -> Option<Duration> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    std::time::SystemTime::now().duration_since(modified).ok()
}

#[cfg(not(test))]
fn spawn_background_install() -> Result<()> {
    let exe = env::current_exe().context("Failed to resolve unity-cli executable")?;
    let mut command = Command::new(exe);
    command
        .args(["lsp", "install"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No new console window; keep Unicode paths as native OS strings.
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    crate::daemon::spawn::spawn_detached(&mut command)
        .context("Failed to spawn background C# LSP install")?;
    Ok(())
}

#[cfg(test)]
fn spawn_background_install() -> Result<()> {
    Ok(())
}

fn applies_edit(tool_name: &str, params: &Value) -> bool {
    match tool_name {
        "write_csharp_file" | "create_csharp_file" | "apply_csharp_edits" => {
            params.get("apply").and_then(Value::as_bool).unwrap_or(true)
        }
        "rename_symbol"
        | "replace_symbol_body"
        | "insert_before_symbol"
        | "insert_after_symbol"
        | "remove_symbol" => get_apply(params),
        _ => false,
    }
}

fn execute_via_daemon(tool_name: &str, params: &Value, project_root: &Path) -> Result<Value> {
    let _ = lsp_manager::ensure_local(false)?;

    match lspd::call_tool(tool_name, params, project_root) {
        Ok(value) => Ok(value),
        Err(first_error)
            if first_error.is::<lspd::NotSent>()
                || (!applies_edit(tool_name, params)
                    && is_daemon_transport_error(&first_error)) =>
        {
            let _ = lspd::start_background()?;
            lspd::call_tool(tool_name, params, project_root)
        }
        Err(error) => Err(error),
    }
}

fn is_daemon_transport_error(error: &anyhow::Error) -> bool {
    let text = format!("{error:#}").to_ascii_lowercase();
    [
        "failed to connect",
        "connection refused",
        "no such file or directory",
        "returned empty response",
        "broken pipe",
        "timed out",
    ]
    .iter()
    .any(|needle| text.contains(needle))
}

pub fn execute_direct(tool_name: &str, params: &Value, project_root: &Path) -> Result<Value> {
    let first = execute_once(tool_name, params, project_root);
    match first {
        Ok(value) => Ok(value),
        Err(error) if is_retryable_session_error(&error) => {
            reset_cached_session();
            if applies_edit(tool_name, params) {
                return Err(
                    error.context("LSP edit outcome unknown. Check the file before retrying")
                );
            }
            execute_once(tool_name, params, project_root)
        }
        Err(error) => Err(error),
    }
}

fn execute_once(tool_name: &str, params: &Value, project_root: &Path) -> Result<Value> {
    let canonical_root = canonical_project_root(project_root);
    let mut cache = session_cache()
        .lock()
        .map_err(|_| anyhow!("Failed to lock LSP session cache"))?;

    let should_restart = match cache.as_mut() {
        Some(cached) => cached.project_root != canonical_root || !cached.session.is_running(),
        None => true,
    };
    if should_restart {
        *cache = Some(CachedSession {
            project_root: canonical_root.clone(),
            session: LspSession::start(&canonical_root)?,
        });
    }

    let cached = cache
        .as_mut()
        .ok_or_else(|| anyhow!("Failed to initialize cached LSP session"))?;

    match tool_name {
        "get_symbols" => handle_get_symbols(&mut cached.session, &canonical_root, params),
        "find_symbol" => handle_find_symbol(&mut cached.session, &canonical_root, params),
        "find_refs" => handle_find_refs(&mut cached.session, &canonical_root, params),
        "build_index" => handle_build_index(&mut cached.session, &canonical_root, params),
        "rename_symbol" => handle_rename_symbol(&mut cached.session, &canonical_root, params),
        "replace_symbol_body" => {
            handle_replace_symbol_body(&mut cached.session, &canonical_root, params)
        }
        "insert_before_symbol" => {
            handle_insert_symbol(&mut cached.session, &canonical_root, params, false)
        }
        "insert_after_symbol" => {
            handle_insert_symbol(&mut cached.session, &canonical_root, params, true)
        }
        "remove_symbol" => handle_remove_symbol(&mut cached.session, &canonical_root, params),
        "validate_text_edits" => {
            handle_validate_text_edits(&mut cached.session, &canonical_root, params)
        }
        "write_csharp_file" => {
            handle_write_csharp_file(&mut cached.session, &canonical_root, params)
        }
        "create_csharp_file" => {
            handle_create_csharp_file(&mut cached.session, &canonical_root, params)
        }
        "apply_csharp_edits" => {
            handle_apply_csharp_edits(&mut cached.session, &canonical_root, params)
        }
        _ => Err(anyhow!("Unsupported LSP tool: {tool_name}")),
    }
}

fn canonical_project_root(project_root: &Path) -> PathBuf {
    project_root
        .canonicalize()
        .unwrap_or_else(|_| project_root.to_path_buf())
}

fn reset_cached_session() {
    if let Ok(mut cache) = session_cache().lock() {
        *cache = None;
    }
}

fn is_retryable_session_error(error: &anyhow::Error) -> bool {
    let text = error.to_string().to_ascii_lowercase();
    [
        "lsp process ended before response",
        "lsp request timed out",
        "failed to write lsp",
        "failed to flush lsp",
        "lsp response missing",
        "lsp response contained null",
        "failed to read lsp",
        "broken pipe",
        "connection reset",
    ]
    .iter()
    .any(|needle| text.contains(needle))
}

fn handle_get_symbols(
    session: &mut LspSession,
    project_root: &Path,
    params: &Value,
) -> Result<Value> {
    let path = params
        .get("path")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("get_symbols requires `path`"))?;
    let rel = normalize_rel_or_abs_path(project_root, path)?;

    if !rel.to_ascii_lowercase().ends_with(".cs") {
        return Err(anyhow!("Only .cs files are supported"));
    }

    let abs = project_root.join(&rel);
    if !abs.exists() {
        return Err(anyhow!("File not found: {rel}"));
    }

    let uri = file_uri(&abs, session.file_uri_encoding)?;
    let response = session.request(
        "textDocument/documentSymbol",
        json!({
            "textDocument": {
                "uri": uri
            }
        }),
    )?;

    let mut symbols = Vec::new();
    collect_document_symbols(&response, None, &mut symbols);

    Ok(json!({
        "success": true,
        "path": rel,
        "symbols": symbols,
        "backend": "lsp"
    }))
}

fn handle_find_symbol(
    session: &mut LspSession,
    project_root: &Path,
    params: &Value,
) -> Result<Value> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("find_symbol requires `name`"))?;
    let kind_filter = params
        .get("kind")
        .and_then(Value::as_str)
        .map(|value| value.to_ascii_lowercase());
    let scope = params
        .get("scope")
        .and_then(Value::as_str)
        .unwrap_or("all")
        .to_ascii_lowercase();
    let exact = params
        .get("exact")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let response = session.request("workspace/symbol", json!({ "query": name, "scope": scope }))?;
    let items = response.as_array().cloned().unwrap_or_default();

    let mut grouped: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let mut total = 0usize;

    for item in items {
        let symbol_name = match item.get("name").and_then(Value::as_str) {
            Some(value) if !value.is_empty() => value,
            _ => continue,
        };

        if exact {
            if symbol_name != name {
                continue;
            }
        } else if !symbol_name.contains(name) {
            continue;
        }

        let kind = item
            .get("kindName")
            .and_then(Value::as_str)
            .unwrap_or_else(|| {
                let kind_number = item.get("kind").and_then(Value::as_i64).unwrap_or(0);
                kind_from_lsp(kind_number)
            });
        if let Some(expected_kind) = &kind_filter {
            if kind != expected_kind {
                continue;
            }
        }

        let uri = match item.pointer("/location/uri").and_then(Value::as_str) {
            Some(value) => value,
            None => continue,
        };
        let rel_path = match uri_to_rel_path(project_root, uri, session.file_uri_encoding) {
            Some(value) => value,
            None => continue,
        };

        if !path_matches_scope(&rel_path, &scope) {
            continue;
        }

        let line = item
            .pointer("/location/range/start/line")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize
            + 1;
        let column = item
            .pointer("/location/range/start/character")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize
            + 1;

        grouped.entry(rel_path).or_default().push(json!({
            "name": symbol_name,
            "kind": kind,
            "line": line,
            "column": column,
            "namePath": item
                .get("namePath")
                .and_then(Value::as_str)
                .map(normalize_name_path),
            "container": item.get("containerName").and_then(Value::as_str)
        }));
        total += 1;
    }

    let results = grouped
        .into_iter()
        .map(|(path, symbols)| json!({ "path": path, "symbols": symbols }))
        .collect::<Vec<_>>();

    Ok(json!({
        "success": true,
        "results": results,
        "total": total,
        "backend": "lsp"
    }))
}

fn handle_find_refs(
    session: &mut LspSession,
    project_root: &Path,
    params: &Value,
) -> Result<Value> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("find_refs requires `name`"))?;

    let scope = params
        .get("scope")
        .and_then(Value::as_str)
        .unwrap_or("all")
        .to_ascii_lowercase();
    let start_after = params.get("startAfter").and_then(Value::as_str);
    let path_filter = params.get("path").and_then(Value::as_str);
    let page_size = params
        .get("pageSize")
        .and_then(Value::as_u64)
        .unwrap_or(50)
        .clamp(1, 1000) as usize;
    let max_bytes = params
        .get("maxBytes")
        .and_then(Value::as_u64)
        .unwrap_or((1024 * 64) as u64)
        .clamp(128, (1024 * 1024) as u64) as usize;
    let max_matches_per_file = params
        .get("maxMatchesPerFile")
        .and_then(Value::as_u64)
        .unwrap_or(5)
        .clamp(1, 100) as usize;

    let response = session.request(
        "unitycli/referencesByName",
        json!({ "name": name, "scope": scope,
            "path": path_filter, "startAfter": start_after,
            "pageSize": page_size, "maxMatchesPerFile": max_matches_per_file,
            "snippetContext": params["snippetContext"].as_u64().unwrap_or(1).min(20) }),
    )?;
    let mut refs = response.as_array().cloned().unwrap_or_default();

    refs.sort_by(|a, b| {
        let a_path = ref_path(project_root, a, session.file_uri_encoding).unwrap_or_default();
        let b_path = ref_path(project_root, b, session.file_uri_encoding).unwrap_or_default();
        let a_line = a.get("line").and_then(Value::as_u64).unwrap_or(0);
        let b_line = b.get("line").and_then(Value::as_u64).unwrap_or(0);
        let a_col = a.get("column").and_then(Value::as_u64).unwrap_or(0);
        let b_col = b.get("column").and_then(Value::as_u64).unwrap_or(0);
        a_path
            .cmp(&b_path)
            .then(a_line.cmp(&b_line))
            .then(a_col.cmp(&b_col))
    });

    let mut grouped: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let mut total = 0usize;
    let mut bytes = 0usize;
    let mut truncated = false;
    let mut last_path: Option<String> = None;

    let mut seen = BTreeMap::<String, usize>::new();
    for item in refs {
        let Some(path) = ref_path(project_root, &item, session.file_uri_encoding) else {
            continue;
        };

        let Some(offset) = crate::local_tools::reference_offset(start_after, &path) else {
            continue;
        };

        if !path_matches_scope(&path, &scope) {
            continue;
        }

        if let Some(filter) = path_filter {
            if !path.contains(filter) {
                continue;
            }
        }

        // Older servers ignore page parameters and return every match without ordinals.
        let ordinal = item["ordinal"]
            .as_u64()
            .map(|n| n as usize)
            .unwrap_or_else(|| {
                let count = seen.entry(path.clone()).or_default();
                *count += 1;
                *count
            });
        if ordinal <= offset || ordinal > max_matches_per_file {
            continue;
        }
        if total >= page_size {
            truncated = true;
            break;
        }

        let refs_for_file = grouped.entry(path.clone()).or_default();

        let line = item.get("line").and_then(Value::as_u64).unwrap_or(1) as usize;
        let column = item.get("column").and_then(Value::as_u64).unwrap_or(1) as usize;
        let snippet = item
            .get("snippet")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();

        let mut entry = json!({
            "line": line,
            "column": column,
            "snippet": snippet
        });

        if item["snippetTruncated"] == true {
            entry["snippetTruncated"] = json!(true);
        }
        let entry_bytes = serde_json::to_vec(&entry)
            .context("Failed to serialize LSP reference entry")?
            .len();
        if total > 0 && bytes + entry_bytes > max_bytes {
            truncated = true;
            break;
        }

        bytes += entry_bytes;
        total += 1;
        last_path = Some(format!("{path}#{ordinal}"));
        refs_for_file.push(entry);
    }

    let results = grouped
        .into_iter()
        .filter(|(_, references)| !references.is_empty())
        .map(|(path, references)| json!({ "path": path, "references": references }))
        .collect::<Vec<_>>();

    let mut response = json!({
        "success": true,
        "results": results,
        "total": total,
        "truncated": truncated,
        "backend": "lsp"
    });

    if truncated {
        if let Some(cursor) = last_path {
            response["cursor"] = Value::String(cursor);
        }
    }

    Ok(response)
}

fn handle_build_index(
    session: &mut LspSession,
    project_root: &Path,
    params: &Value,
) -> Result<Value> {
    let mut request_params = serde_json::Map::new();
    for key in ["outputPath", "scope", "excludePackageCache"] {
        if let Some(value) = params.get(key) {
            request_params.insert(key.to_string(), value.clone());
        }
    }

    let result = session.request("unitycli/buildCodeIndex", Value::Object(request_params))?;
    let success = result
        .get("success")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let count = result.get("count").and_then(Value::as_u64).unwrap_or(0);
    let rel_output = result
        .get("outputPath")
        .and_then(Value::as_str)
        .map(|value| to_project_relative_or_raw(project_root, value));

    let mut response = json!({
        "success": success,
        "indexedFiles": result.get("indexedFiles"),
        "indexedSymbols": result["indexedSymbols"].as_u64().unwrap_or(count),
        "skipped": result.get("skipped").cloned().unwrap_or(json!([])),
        "generatedAtEpochMs": now_epoch_ms(),
        "backend": "lsp"
    });

    if let Some(index_path) = rel_output {
        response["indexPath"] = Value::String(index_path);
    }

    if success {
        let mut cache = crate::local_tools::build_search_cache(project_root.to_owned(), params)?;
        cache["backend"] = json!("lsp");
        cache["outputPath"] = response["indexPath"].take();
        response = cache;
    }
    response["raw"] = result;
    Ok(response)
}

fn require_relative_path(project_root: &Path, params: &Value, tool_name: &str) -> Result<String> {
    let path = params
        .get("relative")
        .or_else(|| params.get("path"))
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("{tool_name} requires `relative`"))?;
    normalize_rel_or_abs_path(project_root, path)
}

fn require_name_path(params: &Value, tool_name: &str) -> Result<String> {
    params
        .get("namePath")
        .and_then(Value::as_str)
        .map(normalize_name_path)
        .ok_or_else(|| anyhow!("{tool_name} requires `namePath`"))
}

fn normalize_name_path(raw: &str) -> String {
    raw.trim()
        .replace('.', "/")
        .split('/')
        .filter(|segment| !segment.trim().is_empty())
        .map(str::trim)
        .collect::<Vec<_>>()
        .join("/")
}

fn get_apply(params: &Value) -> bool {
    params
        .get("apply")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

fn handle_rename_symbol(
    session: &mut LspSession,
    project_root: &Path,
    params: &Value,
) -> Result<Value> {
    let rel = require_relative_path(project_root, params, "rename_symbol")?;
    let name_path = require_name_path(params, "rename_symbol")?;
    let new_name = params
        .get("newName")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("rename_symbol requires `newName`"))?;
    let apply = get_apply(params);

    let abs = project_root.join(&rel);
    if !abs.exists() {
        return Err(anyhow!("File not found: {rel}"));
    }

    let result = session.request(
        "unitycli/renameByNamePath",
        json!({
            "relative": rel,
            "namePath": name_path,
            "newName": new_name,
            "apply": apply
        }),
    )?;

    normalize_lsp_write_result("rename_symbol", params, result)
}

fn handle_replace_symbol_body(
    session: &mut LspSession,
    project_root: &Path,
    params: &Value,
) -> Result<Value> {
    let rel = require_relative_path(project_root, params, "replace_symbol_body")?;
    let name_path = require_name_path(params, "replace_symbol_body")?;
    let body = params
        .get("body")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("replace_symbol_body requires `body`"))?;
    let apply = get_apply(params);

    let abs = project_root.join(&rel);
    if !abs.exists() {
        return Err(anyhow!("File not found: {rel}"));
    }

    let result = session.request(
        "unitycli/replaceSymbolBody",
        json!({
            "relative": rel,
            "namePath": name_path,
            "body": body,
            "apply": apply
        }),
    )?;

    normalize_lsp_write_result("replace_symbol_body", params, result)
}

fn handle_insert_symbol(
    session: &mut LspSession,
    project_root: &Path,
    params: &Value,
    after: bool,
) -> Result<Value> {
    let tool_name = if after {
        "insert_after_symbol"
    } else {
        "insert_before_symbol"
    };
    let rel = require_relative_path(project_root, params, tool_name)?;
    let name_path = require_name_path(params, tool_name)?;
    let text = params
        .get("text")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("{tool_name} requires `text`"))?;
    let apply = get_apply(params);

    let abs = project_root.join(&rel);
    if !abs.exists() {
        return Err(anyhow!("File not found: {rel}"));
    }

    let method = if after {
        "unitycli/insertAfterSymbol"
    } else {
        "unitycli/insertBeforeSymbol"
    };

    let result = session.request(
        method,
        json!({
            "relative": rel,
            "namePath": name_path,
            "text": text,
            "apply": apply
        }),
    )?;

    normalize_lsp_write_result(tool_name, params, result)
}

fn handle_remove_symbol(
    session: &mut LspSession,
    project_root: &Path,
    params: &Value,
) -> Result<Value> {
    let rel = require_relative_path(project_root, params, "remove_symbol")?;
    let name_path = require_name_path(params, "remove_symbol")?;
    let apply = get_apply(params);
    let fail_on_references = params.get("failOnReferences").and_then(Value::as_bool);
    let remove_empty_file = params
        .get("removeEmptyFile")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let abs = project_root.join(&rel);
    if !abs.exists() {
        return Err(anyhow!("File not found: {rel}"));
    }

    let request = build_remove_symbol_request(
        &rel,
        &name_path,
        apply,
        fail_on_references,
        remove_empty_file,
    );

    let result = session.request("unitycli/removeSymbol", request)?;

    normalize_lsp_write_result("remove_symbol", params, result)
}

fn handle_write_csharp_file(
    session: &mut LspSession,
    project_root: &Path,
    params: &Value,
) -> Result<Value> {
    let rel = require_relative_path(project_root, params, "write_csharp_file")?;
    let new_text = params
        .get("newText")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("write_csharp_file requires `newText`"))?;
    let validate = params
        .get("validate")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let apply = params.get("apply").and_then(Value::as_bool).unwrap_or(true);
    let format = params
        .get("format")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let result = session.request(
        "unitycli/writeCSharpFile",
        json!({
            "relative": rel,
            "newText": new_text,
            "validate": validate,
            "apply": apply,
            "format": format
        }),
    )?;

    normalize_lsp_write_result("write_csharp_file", params, result)
}

fn handle_create_csharp_file(
    session: &mut LspSession,
    project_root: &Path,
    params: &Value,
) -> Result<Value> {
    let rel = require_relative_path(project_root, params, "create_csharp_file")?;
    let text = params
        .get("text")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("create_csharp_file requires `text`"))?;
    let overwrite = params
        .get("overwrite")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let validate = params
        .get("validate")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let apply = params.get("apply").and_then(Value::as_bool).unwrap_or(true);

    let result = session.request(
        "unitycli/createCSharpFile",
        json!({
            "relative": rel,
            "text": text,
            "overwrite": overwrite,
            "validate": validate,
            "apply": apply
        }),
    )?;

    normalize_lsp_write_result("create_csharp_file", params, result)
}

fn handle_apply_csharp_edits(
    session: &mut LspSession,
    project_root: &Path,
    params: &Value,
) -> Result<Value> {
    let files = params
        .get("files")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow!("apply_csharp_edits requires `files`"))?;
    if files.is_empty() {
        return Err(anyhow!("apply_csharp_edits requires at least one file"));
    }

    let normalized_files = files
        .iter()
        .map(|file| {
            let rel = require_relative_path(project_root, file, "apply_csharp_edits")?;
            let new_text = file
                .get("newText")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow!("apply_csharp_edits file requires `newText`"))?;
            Ok(json!({
                "relative": rel,
                "newText": new_text
            }))
        })
        .collect::<Result<Vec<_>>>()?;
    let validate = params
        .get("validate")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let apply = params.get("apply").and_then(Value::as_bool).unwrap_or(true);
    let format = params
        .get("format")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let result = session.request(
        "unitycli/applyCSharpEdits",
        json!({
            "files": normalized_files,
            "validate": validate,
            "apply": apply,
            "format": format
        }),
    )?;

    normalize_lsp_write_result("apply_csharp_edits", params, result)
}

fn build_remove_symbol_request(
    rel: &str,
    name_path: &str,
    apply: bool,
    fail_on_references: Option<bool>,
    remove_empty_file: bool,
) -> Value {
    let mut request = json!({
        "relative": rel,
        "namePath": name_path,
        "apply": apply,
        "removeEmptyFile": remove_empty_file
    });
    if let Some(value) = fail_on_references {
        request["failOnReferences"] = json!(value);
    }
    request
}

fn handle_validate_text_edits(
    session: &mut LspSession,
    project_root: &Path,
    params: &Value,
) -> Result<Value> {
    let rel = require_relative_path(project_root, params, "validate_text_edits")?;
    let new_text = params
        .get("newText")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("validate_text_edits requires `newText`"))?;

    let abs = project_root.join(&rel);
    if !abs.exists() {
        return Err(anyhow!("File not found: {rel}"));
    }

    let result = session.request(
        "unitycli/validateTextEdits",
        json!({
            "relative": rel,
            "newText": new_text
        }),
    )?;

    let mut response = json!({ "backend": "lsp" });
    if let Some(diags) = result.get("diagnostics") {
        response["diagnostics"] = diags.clone();
        response["success"] = json!(true);
    } else {
        response["diagnostics"] = json!([]);
        response["success"] = json!(true);
    }
    Ok(response)
}

fn normalize_lsp_write_result(tool_name: &str, params: &Value, result: Value) -> Result<Value> {
    let mut response = result
        .as_object()
        .cloned()
        .ok_or_else(|| anyhow!("{tool_name} returned invalid LSP result"))?;

    let success = response
        .get("success")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let applied = response
        .get("applied")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    if !response.contains_key("changedFiles") {
        let fallback = params
            .get("relative")
            .or_else(|| params.get("path"))
            .and_then(Value::as_str)
            .and_then(normalize_rel_path)
            .map(|path| vec![Value::String(path)])
            .unwrap_or_default();
        response.insert("changedFiles".to_string(), Value::Array(fallback));
    }

    if !response.contains_key("changedSymbols") {
        let fallback = params
            .get("namePath")
            .and_then(Value::as_str)
            .map(normalize_name_path)
            .map(|path| vec![Value::String(path)])
            .unwrap_or_default();
        response.insert("changedSymbols".to_string(), Value::Array(fallback));
    }

    if !response.contains_key("diagnostics") {
        response.insert("diagnostics".to_string(), json!([]));
    }

    if !response.contains_key("diffPreview") {
        let preview_entries = response
            .remove("preview")
            .map(|preview| {
                let path = params
                    .get("relative")
                    .or_else(|| params.get("path"))
                    .and_then(Value::as_str)
                    .and_then(normalize_rel_path)
                    .unwrap_or_else(|| "<multiple>".to_string());
                json!([{ "path": path, "preview": preview }])
            })
            .unwrap_or_else(|| json!([]));
        response.insert("diffPreview".to_string(), preview_entries);
    }

    let reason = response
        .remove("reason")
        .or_else(|| response.remove("error"))
        .unwrap_or_else(|| {
            if success && applied {
                json!("applied")
            } else if success {
                json!("preview")
            } else {
                json!("failed")
            }
        });
    response.insert("reason".to_string(), reason);
    response.insert("success".to_string(), Value::Bool(success));
    response.insert("applied".to_string(), Value::Bool(applied));
    response.insert("backend".to_string(), json!("lsp"));

    Ok(Value::Object(response))
}

fn collect_document_symbols(value: &Value, container: Option<&str>, out: &mut Vec<Value>) {
    let Some(items) = value.as_array() else {
        return;
    };

    for item in items {
        let Some(name) = item.get("name").and_then(Value::as_str) else {
            continue;
        };
        if name.is_empty() {
            continue;
        }

        let kind = item
            .get("kindName")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| {
                let kind_number = item.get("kind").and_then(Value::as_i64).unwrap_or(0);
                kind_from_lsp(kind_number).to_string()
            });
        let line = item
            .pointer("/range/start/line")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize
            + 1;
        let column = item
            .pointer("/range/start/character")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize
            + 1;

        let mut symbol = serde_json::Map::new();
        symbol.insert("name".to_string(), Value::String(name.to_string()));
        symbol.insert("kind".to_string(), Value::String(kind));
        symbol.insert("line".to_string(), Value::Number(line.into()));
        symbol.insert("column".to_string(), Value::Number(column.into()));
        let parent_name = item.get("container").and_then(Value::as_str).or(container);
        if let Some(parent_name) = parent_name {
            symbol.insert(
                "container".to_string(),
                Value::String(parent_name.to_string()),
            );
        }
        if let Some(name_path) = item.get("namePath").and_then(Value::as_str) {
            symbol.insert(
                "namePath".to_string(),
                Value::String(normalize_name_path(name_path)),
            );
        }
        if let Some(container_path) = item.get("containerPath").and_then(Value::as_str) {
            symbol.insert(
                "containerPath".to_string(),
                Value::String(normalize_name_path(container_path)),
            );
        }
        if !symbol.contains_key("namePath") {
            let fallback_name_path = item
                .get("containerPath")
                .and_then(Value::as_str)
                .map(normalize_name_path)
                .or_else(|| {
                    item.get("container")
                        .and_then(Value::as_str)
                        .map(normalize_name_path)
                })
                .or_else(|| container.map(normalize_name_path))
                .map(|prefix| format!("{prefix}/{name}"))
                .unwrap_or_else(|| name.to_string());
            symbol.insert("namePath".to_string(), Value::String(fallback_name_path));
        }
        out.push(Value::Object(symbol));

        collect_document_symbols(
            item.get("children").unwrap_or(&Value::Null),
            Some(parent_name.unwrap_or(name)),
            out,
        );
    }
}

fn kind_from_lsp(kind: i64) -> &'static str {
    match kind {
        3 => "namespace",
        5 => "class",
        6 => "method",
        7 => "property",
        8 => "field",
        9 => "constructor",
        10 => "enum",
        11 => "interface",
        23 => "struct",
        _ => "unknown",
    }
}

fn path_matches_scope(path: &str, scope: &str) -> bool {
    match scope {
        "assets" => path.starts_with("Assets/"),
        "packages" => path.starts_with("Packages/") || path.starts_with("Library/PackageCache/"),
        "embedded" => path.starts_with("Packages/"),
        "library" => path.starts_with("Library/PackageCache/"),
        _ => true,
    }
}

// Only legacy server responses may contain an absolute path without a matching root.
fn legacy_response_path(raw: &str) -> Option<String> {
    let mut normalized = raw.trim().replace('\\', "/");
    while normalized.starts_with("./") {
        normalized = normalized[2..].to_string();
    }
    normalized = normalized.trim_start_matches('/').to_string();

    let prefixes = ["Assets/", "Packages/", "Library/PackageCache/"];
    if let Some(start) = prefixes
        .iter()
        .filter_map(|prefix| normalized.find(prefix))
        .min()
    {
        normalized = normalized[start..].to_string();
    }

    if !prefixes.iter().any(|prefix| normalized.starts_with(prefix)) {
        return None;
    }

    let parts = normalized
        .split('/')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>();
    if parts.contains(&"..") {
        return None;
    }

    Some(parts.join("/"))
}

fn file_uri(path: &Path, encoded: bool) -> Result<String> {
    if !encoded {
        return Ok(format!(
            "file://{}",
            path.to_string_lossy().replace('\\', "/")
        ));
    }

    url::Url::from_file_path(path)
        .map(|uri| uri.to_string())
        .map_err(|()| anyhow!("LSP file paths must be absolute"))
}

fn uri_to_rel_path(project_root: &Path, uri: &str, encoded: bool) -> Option<String> {
    if !uri.starts_with("file://") {
        return None;
    }

    let path = if encoded {
        url::Url::parse(uri).ok()?.to_file_path().ok()?
    } else {
        PathBuf::from(uri.trim_start_matches("file://").replace('\\', "/"))
    };
    let rel = path
        .strip_prefix(project_root)
        .ok()
        .map(|value| value.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|| path.to_string_lossy().replace('\\', "/"));

    if encoded {
        normalize_rel_path(&rel)
    } else {
        legacy_response_path(&rel)
    }
}

fn ref_path(project_root: &Path, item: &Value, encoded: bool) -> Option<String> {
    let path = item.get("path").and_then(Value::as_str)?;
    if path.starts_with("file://") {
        return uri_to_rel_path(project_root, path, encoded);
    }
    normalize_rel_path(path)
}

fn to_project_relative_or_raw(project_root: &Path, raw: &str) -> String {
    let input = PathBuf::from(raw);
    if input.is_absolute() {
        if let Ok(rel) = input.strip_prefix(project_root) {
            return rel.to_string_lossy().replace('\\', "/");
        }
    }
    raw.replace('\\', "/")
}

fn now_epoch_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn lsp_mode_is_set() -> bool {
    env::var("UNITY_CLI_LSP_MODE").is_ok_and(|value| !value.trim().is_empty())
}

fn lsp_mode() -> LspMode {
    let raw = env::var("UNITY_CLI_LSP_MODE")
        .ok()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();

    match raw.as_str() {
        "required" => LspMode::Required,
        "" | "auto" => LspMode::Auto,
        _ => LspMode::Off,
    }
}

fn lsp_timeout() -> Duration {
    Duration::from_millis(DEFAULT_TIMEOUT_MS)
}

fn resolve_lsp_command() -> Result<LspCommand> {
    let binary = lsp_manager::ensure_local(false)?;
    Ok(LspCommand {
        program: binary.to_string_lossy().to_string(),
        args: Vec::new(),
    })
}

struct LspSession {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<Value>,
    next_id: u64,
    timeout: Duration,
    file_uri_encoding: bool,
}

impl LspSession {
    fn start(project_root: &Path) -> Result<Self> {
        let command = resolve_lsp_command()?;

        let mut child = Command::new(&command.program)
            .args(&command.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .with_context(|| {
                format!(
                    "Failed to start LSP command: {} {}",
                    command.program,
                    command.args.join(" ")
                )
            })?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| anyhow!("Failed to open LSP stdin"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow!("Failed to open LSP stdout"))?;

        if let Some(mut stderr) = child.stderr.take() {
            thread::spawn(move || {
                let mut buffer = Vec::new();
                let _ = stderr.read_to_end(&mut buffer);
            });
        }

        let rx = spawn_reader(stdout);
        let mut session = Self {
            child,
            stdin,
            rx,
            next_id: 1,
            timeout: lsp_timeout(),
            file_uri_encoding: false,
        };

        // Older published servers treat file URIs as unescaped path strings.
        let ping = session.request("unitycli/ping", json!({}))?;
        session.file_uri_encoding =
            ping.get("fileUriEncoding").and_then(Value::as_bool) == Some(true);
        session.initialize(project_root)?;
        Ok(session)
    }

    fn initialize(&mut self, project_root: &Path) -> Result<()> {
        let id = self.next_request_id();
        self.write_message(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "initialize",
            "params": {
                "processId": std::process::id(),
                "rootUri": file_uri(project_root, self.file_uri_encoding)?,
                "capabilities": {}
            }
        }))?;
        let _ = self.wait_response(id)?;
        self.write_message(&json!({
            "jsonrpc": "2.0",
            "method": "initialized",
            "params": {}
        }))?;
        Ok(())
    }

    fn request(&mut self, method: &str, params: Value) -> Result<Value> {
        let id = self.next_request_id();
        self.write_message(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        }))?;
        self.wait_response(id)
    }

    fn terminate(&mut self) -> Result<()> {
        if self.child.try_wait()?.is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        Ok(())
    }

    fn is_running(&mut self) -> bool {
        self.child
            .try_wait()
            .map(|status| status.is_none())
            .unwrap_or(false)
    }

    fn next_request_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn write_message(&mut self, payload: &Value) -> Result<()> {
        let json = serde_json::to_vec(payload).context("Failed to serialize LSP payload")?;
        let header = format!("Content-Length: {}\r\n\r\n", json.len());
        self.stdin
            .write_all(header.as_bytes())
            .context("Failed to write LSP header")?;
        self.stdin
            .write_all(&json)
            .context("Failed to write LSP payload")?;
        self.stdin.flush().context("Failed to flush LSP stdin")?;
        Ok(())
    }

    fn wait_response(&self, id: u64) -> Result<Value> {
        let deadline = Instant::now() + self.timeout;
        loop {
            let now = Instant::now();
            if now >= deadline {
                return Err(anyhow!("LSP request timed out"));
            }
            let remaining = deadline.saturating_duration_since(now);

            let message = self
                .rx
                .recv_timeout(remaining)
                .context("LSP process ended before response")?;

            if !id_matches(&message, id) {
                continue;
            }

            if let Some(error) = message.get("error") {
                let code = error.get("code").and_then(Value::as_i64).unwrap_or(-1);
                let text = error
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown LSP error");
                return Err(anyhow!("LSP error ({code}): {text}"));
            }

            let result = message
                .get("result")
                .cloned()
                .ok_or_else(|| anyhow!("LSP response missing `result`"))?;
            if result.is_null() {
                return Err(anyhow!("LSP response contained null `result`"));
            }
            return Ok(result);
        }
    }
}

impl Drop for LspSession {
    fn drop(&mut self) {
        let _ = self.terminate();
    }
}

fn id_matches(message: &Value, id: u64) -> bool {
    if let Some(value) = message.get("id") {
        if value.as_u64() == Some(id) {
            return true;
        }
        if let Some(number) = value.as_i64() {
            return number >= 0 && number as u64 == id;
        }
        if let Some(text) = value.as_str() {
            return text.parse::<u64>().ok() == Some(id);
        }
    }
    false
}

fn spawn_reader(stdout: ChildStdout) -> Receiver<Value> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        loop {
            match read_message(&mut reader) {
                Ok(Some(message)) => {
                    if tx.send(message).is_err() {
                        break;
                    }
                }
                Ok(None) => break,
                Err(_) => break,
            }
        }
    });
    rx
}

fn read_message(reader: &mut BufReader<ChildStdout>) -> Result<Option<Value>> {
    let mut header = Vec::new();
    let mut byte = [0u8; 1];

    loop {
        let read = reader
            .read(&mut byte)
            .context("Failed to read LSP header byte")?;
        if read == 0 {
            if header.is_empty() {
                return Ok(None);
            }
            return Err(anyhow!("Unexpected EOF while reading LSP header"));
        }

        header.push(byte[0]);
        if header.len() > MAX_HEADER_BYTES {
            return Err(anyhow!("LSP header exceeded maximum size"));
        }

        if header.ends_with(b"\r\n\r\n") {
            break;
        }
    }

    let header_text = String::from_utf8(header).context("LSP header is not valid UTF-8")?;
    let mut content_length: Option<usize> = None;
    for line in header_text.split("\r\n") {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        if key.trim().eq_ignore_ascii_case("Content-Length") {
            content_length = value.trim().parse::<usize>().ok();
            break;
        }
    }

    let length = content_length.ok_or_else(|| anyhow!("LSP header missing Content-Length"))?;
    let mut body = vec![0u8; length];
    reader
        .read_exact(&mut body)
        .context("Failed to read LSP payload")?;

    let message: Value =
        serde_json::from_slice(&body).context("Failed to parse LSP payload JSON")?;
    Ok(Some(message))
}

#[cfg(test)]
mod tests {
    use anyhow::anyhow;
    use serde_json::{json, Value};
    use tempfile::tempdir;

    #[test]
    fn background_install_claim_is_atomic_and_spawn_failures_allow_retry() {
        use crate::test_env::{env_lock, TestEnvironment};
        use std::sync::atomic::{AtomicUsize, Ordering};
        let lock = env_lock().lock().unwrap_or_else(|p| p.into_inner());
        let _environment = TestEnvironment::new(&lock);
        let marker = super::auto_install_marker().unwrap();
        let error = super::request_background_install_with(|| Err(anyhow!("spawn denied")))
            .expect_err("a spawn failure must be reported");
        assert!(error.to_string().contains("spawn denied"));
        assert!(!marker.exists(), "failed spawn must release the request");
        let diagnostic = crate::lsp_manager::auto_install_diagnostic().unwrap();
        assert_eq!(diagnostic["state"], "failed");
        assert_eq!(diagnostic["error"], "spawn denied");

        let calls = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    super::request_background_install_with(|| {
                        calls.fetch_add(1, Ordering::SeqCst);
                        Ok(())
                    })
                    .unwrap()
                });
            }
        });
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            crate::lsp_manager::auto_install_diagnostic().unwrap()["state"],
            "installing"
        );

        std::fs::File::options()
            .write(true)
            .open(&marker)
            .unwrap()
            .set_times(std::fs::FileTimes::new().set_modified(std::time::SystemTime::UNIX_EPOCH))
            .unwrap();
        super::request_background_install_with(|| {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(())
        })
        .unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 2, "stale requests must retry");
    }

    #[cfg(unix)]
    use std::fs;
    #[cfg(unix)]
    use std::io::BufReader;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    #[cfg(unix)]
    use std::path::Path;
    #[cfg(unix)]
    use std::process::{Command, Stdio};
    #[cfg(unix)]
    use std::sync::{Mutex, OnceLock};
    #[cfg(unix)]
    use std::time::Duration;

    #[cfg(unix)]
    use super::{
        auto_timeout, execute_direct, lsp_mode, maybe_execute, read_message, reset_cached_session,
        route_search, run_with_timeout, LspMode, SearchRoute,
    };
    use super::{
        build_remove_symbol_request, collect_document_symbols, file_uri, get_apply, id_matches,
        is_retryable_session_error, kind_from_lsp, normalize_lsp_write_result, normalize_rel_path,
        path_matches_scope, ref_path, require_name_path, require_relative_path,
        to_project_relative_or_raw, uri_to_rel_path,
    };

    #[cfg(unix)]
    fn env_lock() -> &'static Mutex<()> {
        static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| Mutex::new(()))
    }

    #[cfg(unix)]
    struct EnvVarGuard {
        key: &'static str,
        previous: Option<String>,
    }

    #[cfg(unix)]
    impl EnvVarGuard {
        fn set(key: &'static str, value: &str) -> Self {
            let previous = std::env::var(key).ok();
            std::env::set_var(key, value);
            Self { key, previous }
        }
    }

    #[cfg(unix)]
    impl Drop for EnvVarGuard {
        fn drop(&mut self) {
            if let Some(value) = &self.previous {
                std::env::set_var(self.key, value);
            } else {
                std::env::remove_var(self.key);
            }
        }
    }

    #[cfg(unix)]
    fn setup_fake_lsp_server(tools_root: &Path) -> std::path::PathBuf {
        let install_dir = tools_root
            .join("csharp-lsp")
            .join(crate::lsp_manager::detect_rid());
        fs::create_dir_all(&install_dir).expect("fake lsp install dir should be created");

        let server_path = install_dir.join(crate::lsp_manager::executable_name());
        let script = r#"#!/usr/bin/env python3
import json
import os
import sys

PLAYER_URI = os.environ["FAKE_LSP_PLAYER_URI"]
OUTPUT_PATH = os.environ["FAKE_LSP_OUTPUT_PATH"]

def read_message():
    headers = {}
    while True:
        line = sys.stdin.buffer.readline()
        if line == b"":
            return None
        if line in (b"\r\n", b"\n"):
            break
        if b":" in line:
            key, value = line.decode("utf-8").split(":", 1)
            headers[key.strip().lower()] = value.strip()

    length = int(headers.get("content-length", "0"))
    if length <= 0:
        return None

    payload = sys.stdin.buffer.read(length)
    return json.loads(payload.decode("utf-8"))

def send_message(value):
    raw = json.dumps(value, separators=(",", ":")).encode("utf-8")
    sys.stdout.buffer.write(f"Content-Length: {len(raw)}\r\n\r\n".encode("utf-8"))
    sys.stdout.buffer.write(raw)
    sys.stdout.buffer.flush()

while True:
    message = read_message()
    if message is None:
        break

    method = message.get("method")
    message_id = message.get("id")

    if method == "unitycli/ping":
        send_message({"jsonrpc": "2.0", "id": message_id, "result": {"ok": True, "fileUriEncoding": True}})
    elif method == "initialize":
        send_message({"jsonrpc": "2.0", "id": message_id, "result": {"capabilities": {"documentSymbolProvider": True}}})
    elif method == "initialized":
        continue
    elif method == "textDocument/documentSymbol":
        send_message({"jsonrpc":"2.0","id":message_id,"result":[{"name":"Player","kind":5,"namePath":"Player","range":{"start":{"line":0,"character":0}},"children":[{"name":"Move","kind":6,"namePath":"Player/Move","container":"Player","containerPath":"Player","range":{"start":{"line":2,"character":4}}}]}]})
    elif method == "workspace/symbol":
        assert "scope" in message["params"], "workspace query must forward its scope"
        send_message({"jsonrpc":"2.0","id":message_id,"result":[
            {"name":"Player","kind":5,"namePath":"Player","location":{"uri":PLAYER_URI,"range":{"start":{"line":0,"character":0}}}},
            {"name":"PlayerFactory","kind":5,"namePath":"PlayerFactory","location":{"uri":PLAYER_URI,"range":{"start":{"line":5,"character":1}}}},
            {"name":"Move","kind":6,"namePath":"Player/Move","containerName":"Player","location":{"uri":PLAYER_URI,"range":{"start":{"line":2,"character":4}}}}
        ]})
    elif method == "unitycli/referencesByName":
        assert "scope" in message["params"], "reference query must forward its scope"
        assert "pageSize" in message["params"] and "maxMatchesPerFile" in message["params"]
        assert "startAfter" in message["params"] and "path" in message["params"]
        send_message({"jsonrpc":"2.0","id":message_id,"result":[
            {"path":PLAYER_URI,"line":3,"column":2,"snippet":"Player p;"},
            {"path":PLAYER_URI,"line":4,"column":8,"snippet":"var a = new Player();"},
            {"path":"Assets/Scripts/UserB.cs","line":7,"column":2,"snippet":"Player p;"}
        ]})
    elif method == "unitycli/buildCodeIndex":
        send_message({"jsonrpc":"2.0","id":message_id,"result":{"success":True,"count":4,"indexedFiles":3,"indexedSymbols":4,"outputPath":OUTPUT_PATH}})
    elif method == "unitycli/insertAfterSymbol" and os.getenv("FAKE_LSP_DROP_AFTER_SAVE"):
        with open(os.environ["FAKE_LSP_DROP_AFTER_SAVE"], "a") as output:
            output.write(message["params"]["text"])
        sys.exit(0)
    elif method == "unitycli/validateTextEdits":
        send_message({"jsonrpc":"2.0","id":message_id,"result":{"diagnostics":[{"severity":"warning","message":"sample"}]}})
    elif method in ("unitycli/renameByNamePath","unitycli/replaceSymbolBody","unitycli/insertBeforeSymbol","unitycli/insertAfterSymbol","unitycli/removeSymbol","unitycli/writeCSharpFile","unitycli/createCSharpFile","unitycli/applyCSharpEdits"):
        params = message.get("params", {})
        changed_files = ["Assets/Scripts/Player.cs"]
        if "relative" in params:
            changed_files = [params["relative"]]
        elif "files" in params and params["files"]:
            changed_files = [item.get("relative") for item in params["files"] if item.get("relative")]
        send_message({"jsonrpc":"2.0","id":message_id,"result":{"success":True,"applied":True,"changedFiles":changed_files,"changedSymbols":["Player/Move"],"diagnostics":[],"diffPreview":[],"reason":None}})
    else:
        send_message({"jsonrpc":"2.0","id":message_id,"result":{}})
"#;
        fs::write(&server_path, script).expect("fake lsp server script should be written");
        let mut perms = fs::metadata(&server_path)
            .expect("fake lsp metadata should be readable")
            .permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&server_path, perms).expect("fake lsp should be executable");
        server_path
    }

    #[test]
    fn normalize_rel_path_accepts_assets_packages_and_library() {
        assert_eq!(
            normalize_rel_path("Assets/Scripts/Test.cs").as_deref(),
            Some("Assets/Scripts/Test.cs")
        );
        assert_eq!(
            normalize_rel_path("Packages/com.demo/Runtime/Foo.cs").as_deref(),
            Some("Packages/com.demo/Runtime/Foo.cs")
        );
        assert_eq!(
            normalize_rel_path("Library/PackageCache/com.demo/Bar.cs").as_deref(),
            Some("Library/PackageCache/com.demo/Bar.cs")
        );
    }

    #[test]
    fn rejects_misleading_file_paths() {
        for path in [
            "OtherAssets/First.cs",
            "Other/Packages/X.cs",
            "/other/Assets/X.cs",
            "C:/other/Assets/X.cs",
        ] {
            assert!(
                require_relative_path(
                    std::path::Path::new("."),
                    &json!({"relative": path}),
                    "write_csharp_file"
                )
                .is_err(),
                "{path}"
            );
        }
    }

    #[test]
    fn normalize_rel_path_rejects_parent_traversal() {
        assert!(normalize_rel_path("Assets/../Secrets.cs").is_none());
        assert!(normalize_rel_path("../../Secrets.cs").is_none());
    }

    #[test]
    fn retryable_session_error_detects_transport_failures() {
        let error = anyhow!("Failed to write LSP payload: Broken pipe");
        assert!(is_retryable_session_error(&error));
    }

    #[test]
    fn retryable_session_error_ignores_argument_errors() {
        let error = anyhow!("find_symbol requires `name`");
        assert!(!is_retryable_session_error(&error));
    }

    #[test]
    fn remove_symbol_request_omits_fail_on_references_when_unset() {
        let request = build_remove_symbol_request(
            "Assets/Scripts/Player.cs",
            "Player/Foo",
            false,
            None,
            false,
        );
        assert!(request.get("failOnReferences").is_none());
    }

    #[test]
    fn remove_symbol_request_includes_fail_on_references_when_set() {
        let request = build_remove_symbol_request(
            "Assets/Scripts/Player.cs",
            "Player/Foo",
            true,
            Some(false),
            true,
        );
        assert_eq!(
            request.get("failOnReferences").and_then(Value::as_bool),
            Some(false)
        );
    }

    #[test]
    fn legacy_response_path_extracts_supported_prefix_from_absolute_like_input() {
        assert_eq!(
            super::legacy_response_path("/tmp/workspace/Assets/Scripts/Test.cs").as_deref(),
            Some("Assets/Scripts/Test.cs")
        );
    }

    #[test]
    fn kind_from_lsp_maps_known_values() {
        assert_eq!(kind_from_lsp(3), "namespace");
        assert_eq!(kind_from_lsp(5), "class");
        assert_eq!(kind_from_lsp(23), "struct");
        assert_eq!(kind_from_lsp(999), "unknown");
    }

    #[test]
    fn path_matches_scope_filters_paths() {
        assert!(path_matches_scope("Assets/Scripts/A.cs", "assets"));
        assert!(!path_matches_scope("Packages/com.demo/A.cs", "assets"));
        assert!(path_matches_scope("Packages/com.demo/A.cs", "embedded"));
        assert!(path_matches_scope(
            "Library/PackageCache/com.demo/A.cs",
            "library"
        ));
        assert!(path_matches_scope("whatever", "all"));
    }

    #[test]
    fn uri_and_ref_path_helpers_resolve_project_relative_paths() {
        let root = tempdir().expect("tempdir should succeed");
        let rel = "Assets/Scripts/Player.cs";
        let abs = root.path().join(rel);

        let uri = file_uri(&abs, true).expect("file URI should convert");
        assert_eq!(
            uri_to_rel_path(root.path(), &uri, true).as_deref(),
            Some(rel)
        );
        assert_eq!(
            ref_path(root.path(), &json!({ "path": uri }), true).as_deref(),
            Some(rel)
        );
        assert_eq!(
            ref_path(root.path(), &json!({ "path": rel }), true).as_deref(),
            Some(rel)
        );
    }

    #[test]
    fn uri_to_rel_path_rejects_non_file_uris() {
        let root = tempdir().expect("tempdir should succeed");
        assert!(uri_to_rel_path(root.path(), "https://example.com/file.cs", true).is_none());
    }

    #[test]
    fn canonical_file_uris_preserve_encoded_paths_and_assets_scope() {
        let root = tempfile::Builder::new()
            .prefix("lsp URI 日本語 #%-")
            .tempdir()
            .expect("tempdir should succeed");
        let rel = "Assets/Scripts/日本語 # %20.cs";
        let abs = root.path().join(rel);
        let uri = url::Url::from_file_path(&abs)
            .expect("absolute file path should convert")
            .to_string();

        assert_eq!(
            uri_to_rel_path(root.path(), &uri, true).as_deref(),
            Some(rel)
        );
        assert_eq!(file_uri(&abs, true).expect("file URI should convert"), uri);
        assert!(path_matches_scope(
            &uri_to_rel_path(root.path(), &uri, true).expect("file URI should resolve"),
            "assets"
        ));
    }

    #[cfg(windows)]
    #[test]
    fn canonical_windows_drive_and_unc_uris_resolve_assets_paths() {
        for (root, uri) in [
            (r"C:\repo", "file:///C:/repo/Assets/Player.cs"),
            (
                r"\\server\share\repo",
                "file://server/share/repo/Assets/Player.cs",
            ),
        ] {
            assert_eq!(
                uri_to_rel_path(std::path::Path::new(root), uri, true).as_deref(),
                Some("Assets/Player.cs")
            );
        }
    }

    #[test]
    fn legacy_file_uris_preserve_raw_paths_for_older_servers() {
        let root = tempfile::Builder::new()
            .prefix("legacy URI 日本語 #%-")
            .tempdir()
            .expect("tempdir should succeed");
        let rel = "Assets/日本語 # %20.cs";
        let path = root.path().join(rel);
        let uri = file_uri(&path, false).expect("legacy file URI should convert");

        assert!(uri.ends_with(rel));
        assert_eq!(
            uri_to_rel_path(root.path(), &uri, false).as_deref(),
            Some(rel)
        );
        assert_eq!(
            ref_path(root.path(), &json!({ "path": uri }), false).as_deref(),
            Some(rel)
        );
    }

    #[test]
    fn to_project_relative_or_raw_returns_relative_for_absolute_under_root() {
        let root = tempdir().expect("tempdir should succeed");
        let abs = root.path().join("Assets/Scripts/Enemy.cs");
        let converted = to_project_relative_or_raw(
            root.path(),
            abs.to_str().expect("absolute path should be valid UTF-8"),
        );
        assert_eq!(converted, "Assets/Scripts/Enemy.cs");
        assert_eq!(
            to_project_relative_or_raw(root.path(), "Packages/com.demo/Foo.cs"),
            "Packages/com.demo/Foo.cs"
        );
    }

    #[test]
    fn require_helpers_validate_expected_fields() {
        let params = json!({
            "path": "Assets/Scripts/Player.cs",
            "namePath": "Player/Move"
        });
        assert_eq!(
            require_relative_path(std::path::Path::new("."), &params, "rename_symbol")
                .expect("relative path should parse"),
            "Assets/Scripts/Player.cs"
        );
        assert_eq!(
            require_name_path(&params, "rename_symbol").expect("namePath should parse"),
            "Player/Move"
        );

        let missing_name = require_name_path(&json!({}), "rename_symbol")
            .expect_err("missing namePath should fail");
        assert!(missing_name.to_string().contains("namePath"));
        assert!(require_relative_path(
            std::path::Path::new("."),
            &json!({"relative": "tmp/Player.cs"}),
            "rename_symbol"
        )
        .is_err());
    }

    #[test]
    fn get_apply_defaults_to_false() {
        assert!(!get_apply(&json!({})));
        assert!(get_apply(&json!({ "apply": true })));
    }

    #[test]
    fn normalize_lsp_write_result_adds_contract_fields() {
        let wrapped = normalize_lsp_write_result(
            "rename_symbol",
            &json!({
                "relative": "Assets/Scripts/Player.cs",
                "namePath": "Player/Move"
            }),
            json!({ "success": true, "applied": true }),
        )
        .expect("result should normalize");
        assert_eq!(wrapped["backend"], "lsp");
        assert_eq!(wrapped["changedFiles"], json!(["Assets/Scripts/Player.cs"]));
        assert_eq!(wrapped["changedSymbols"], json!(["Player/Move"]));
    }

    #[test]
    fn collect_document_symbols_flattens_nested_symbols() {
        let payload = json!([
            {
                "name": "Player",
                "kind": 5,
                "range": { "start": { "line": 1, "character": 2 } },
                "children": [
                    {
                        "name": "Move",
                        "kind": 6,
                        "range": { "start": { "line": 3, "character": 4 } }
                    }
                ]
            }
        ]);

        let mut symbols = Vec::new();
        collect_document_symbols(&payload, None, &mut symbols);
        assert_eq!(symbols.len(), 2);
        assert_eq!(symbols[0]["name"], "Player");
        assert_eq!(symbols[1]["container"], "Player");
        assert_eq!(symbols[1]["kind"], "method");
        assert_eq!(symbols[1]["namePath"], "Player/Move");
    }

    #[test]
    fn id_matches_accepts_number_and_string_id() {
        assert!(id_matches(&json!({ "id": 7 }), 7));
        assert!(id_matches(&json!({ "id": "7" }), 7));
        assert!(!id_matches(&json!({ "id": "x" }), 7));
        assert!(!id_matches(&json!({}), 7));
    }

    #[cfg(unix)]
    #[test]
    fn read_message_returns_none_when_stream_is_empty() {
        let mut child = Command::new("bash")
            .arg("-lc")
            .arg("true")
            .stdout(Stdio::piped())
            .spawn()
            .expect("child process should start");
        let stdout = child.stdout.take().expect("stdout should be piped");
        let mut reader = BufReader::new(stdout);
        assert!(read_message(&mut reader)
            .expect("read should succeed")
            .is_none());
        let _ = child.wait();
    }

    #[cfg(unix)]
    #[test]
    fn read_message_parses_content_length_framed_json() {
        let mut child = Command::new("bash")
            .arg("-lc")
            .arg("printf 'Content-Length: 8\\r\\n\\r\\n{\"id\":1}'")
            .stdout(Stdio::piped())
            .spawn()
            .expect("child process should start");
        let stdout = child.stdout.take().expect("stdout should be piped");
        let mut reader = BufReader::new(stdout);
        let message = read_message(&mut reader)
            .expect("message read should succeed")
            .expect("message should exist");
        assert_eq!(message["id"], 1);
        let _ = child.wait();
    }

    #[cfg(unix)]
    #[test]
    fn read_message_rejects_missing_content_length_header() {
        let mut child = Command::new("bash")
            .arg("-lc")
            .arg("printf 'X-Test: 1\\r\\n\\r\\n{}'")
            .stdout(Stdio::piped())
            .spawn()
            .expect("child process should start");
        let stdout = child.stdout.take().expect("stdout should be piped");
        let mut reader = BufReader::new(stdout);
        let error = read_message(&mut reader).expect_err("missing Content-Length should fail");
        assert!(error.to_string().contains("Content-Length"));
        let _ = child.wait();
    }

    #[cfg(unix)]
    #[test]
    fn execute_direct_covers_core_lsp_read_tools() {
        let _guard = env_lock().lock().expect("lock should succeed");
        reset_cached_session();

        let tools_dir = tempdir().expect("tempdir should be created");
        let project_dir = tempdir().expect("tempdir should be created");
        let player_path = project_dir.path().join("Assets/Scripts/Player.cs");
        let userb_path = project_dir.path().join("Assets/Scripts/UserB.cs");
        fs::create_dir_all(
            player_path
                .parent()
                .expect("player path should have parent directory"),
        )
        .expect("assets/scripts dir should be created");
        fs::write(
            &player_path,
            "public class Player { public void Move() {} }\n",
        )
        .expect("player fixture should be written");
        fs::write(&userb_path, "public class UserB { Player p; }\n")
            .expect("user fixture should be written");

        setup_fake_lsp_server(tools_dir.path());
        let _tools = EnvVarGuard::set(
            "UNITY_CLI_TOOLS_ROOT",
            tools_dir
                .path()
                .to_str()
                .expect("tools root path should be valid UTF-8"),
        );
        let _uri = EnvVarGuard::set(
            "FAKE_LSP_PLAYER_URI",
            &file_uri(&player_path, true).expect("file URI should convert"),
        );
        let _out = EnvVarGuard::set(
            "FAKE_LSP_OUTPUT_PATH",
            project_dir
                .path()
                .join("Library/cache/index.json")
                .to_str()
                .expect("output path should be valid UTF-8"),
        );

        let symbols = execute_direct(
            "get_symbols",
            &json!({"path":"Assets/Scripts/Player.cs"}),
            project_dir.path(),
        )
        .expect("get_symbols should succeed");
        assert_eq!(symbols["success"], true);
        assert_eq!(symbols["backend"], "lsp");
        assert!(symbols["symbols"]
            .as_array()
            .expect("symbols should be an array")
            .iter()
            .any(|symbol| symbol["name"] == "Move" && symbol["namePath"] == "Player/Move"));

        let find_symbol = execute_direct(
            "find_symbol",
            &json!({"name":"Player","kind":"class","scope":"assets","exact":true}),
            project_dir.path(),
        )
        .expect("find_symbol should succeed");
        assert_eq!(find_symbol["success"], true);
        assert_eq!(find_symbol["total"], 1);

        let refs = execute_direct(
            "find_refs",
            &json!({"name":"Player","pageSize":1,"maxBytes":65536}),
            project_dir.path(),
        )
        .expect("find_refs should succeed");
        assert_eq!(refs["success"], true);
        assert_eq!(refs["truncated"], true);
        for (size, bytes) in [(1, 65536), (50, 128)] {
            let args = json!({"name":"Player","pageSize":size,"maxBytes":bytes,"startAfter":refs["cursor"]});
            let next = execute_direct("find_refs", &args, project_dir.path()).unwrap();
            assert_eq!(next["results"][0]["references"][0]["line"], 4);
        }
        assert!(refs.get("cursor").is_some());

        let index = execute_direct("build_index", &json!({}), project_dir.path())
            .expect("build_index should succeed");
        assert_eq!(index["success"], true);
        let _root = EnvVarGuard::set("UNITY_PROJECT_ROOT", project_dir.path().to_str().unwrap());
        let _off = EnvVarGuard::set("UNITY_CLI_LSP_MODE", "off");
        let offline = |name, args| {
            crate::local_tools::maybe_execute_local_tool(name, &args)
                .unwrap()
                .unwrap()
        };
        let status = offline("get_index_status", json!({}));
        assert_eq!(status["ready"], true);
        assert_eq!(status["indexPath"], index["indexPath"]);
        assert_eq!(index["outputPath"], "Library/cache/index.json");
        assert_eq!(offline("find_symbol", json!({"name":"Player"}))["total"], 1);
        assert_eq!(
            offline(
                "update_index",
                json!({"paths":["Assets/Scripts/Player.cs"]})
            )["success"],
            true
        );
        assert_eq!(index["backend"], "lsp");
        reset_cached_session();
    }

    #[test]
    fn retry_policy_respects_edit_defaults_and_previews() {
        for tool in [
            "write_csharp_file",
            "create_csharp_file",
            "apply_csharp_edits",
        ] {
            assert!(super::applies_edit(tool, &json!({})));
            assert!(!super::applies_edit(tool, &json!({"apply":false})));
        }
        for tool in [
            "insert_after_symbol",
            "insert_before_symbol",
            "replace_symbol_body",
            "rename_symbol",
            "remove_symbol",
        ] {
            assert!(!super::applies_edit(tool, &json!({})));
            assert!(super::applies_edit(tool, &json!({"apply":true})));
        }
        assert!(!super::applies_edit("get_symbols", &json!({"apply":true})));
    }

    #[cfg(unix)]
    #[test]
    fn lost_daemon_write_response_cannot_fall_back_to_direct() {
        use std::io::BufRead;
        let _guard = env_lock().lock().unwrap_or_else(|p| p.into_inner());
        let tools = tempdir().unwrap();
        setup_fake_lsp_server(tools.path());
        let _tools = EnvVarGuard::set("UNITY_CLI_TOOLS_ROOT", tools.path().to_str().unwrap());
        let _mode = EnvVarGuard::set("UNITY_CLI_LSP_MODE", "auto");
        let socket = crate::daemon::runtime::DaemonRuntimePaths::new("lspd")
            .unwrap()
            .socket_file()
            .unwrap();
        fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let listener = std::os::unix::net::UnixListener::bind(socket).unwrap();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(stream).read_line(&mut line).unwrap();
            assert!(line.contains("write_csharp_file"));
        });
        let params = json!({"relative":"Assets/Player.cs","newText":"class Player {}"});
        let error = maybe_execute("write_csharp_file", &params, tools.path())
            .expect("must not fall back to direct execution")
            .unwrap_err();
        assert!(error.to_string().contains("outcome unknown"));
        server.join().unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn lost_insert_response_does_not_repeat_save() {
        let _guard = env_lock().lock().unwrap_or_else(|p| p.into_inner());
        reset_cached_session();
        let tools = tempdir().unwrap();
        let project = tempdir().unwrap();
        let file = project.path().join("Assets/Player.cs");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "class Player { void Move() {} }").unwrap();
        setup_fake_lsp_server(tools.path());
        let _tools = EnvVarGuard::set("UNITY_CLI_TOOLS_ROOT", tools.path().to_str().unwrap());
        let _uri = EnvVarGuard::set("FAKE_LSP_PLAYER_URI", &file_uri(&file, true).unwrap());
        let _output = EnvVarGuard::set("FAKE_LSP_OUTPUT_PATH", "");
        let _drop = EnvVarGuard::set("FAKE_LSP_DROP_AFTER_SAVE", file.to_str().unwrap());
        let error = execute_direct("insert_after_symbol", &json!({
            "relative":"Assets/Player.cs", "namePath":"Player/Move", "text":"int audit;", "apply":true
        }), project.path()).unwrap_err();
        reset_cached_session();
        assert_eq!(
            fs::read_to_string(file)
                .unwrap()
                .matches("int audit;")
                .count(),
            1
        );
        assert!(error.to_string().contains("outcome unknown"));
    }

    #[cfg(unix)]
    #[test]
    fn execute_direct_covers_lsp_write_tools() {
        let _guard = env_lock().lock().expect("lock should succeed");
        reset_cached_session();

        let tools_dir = tempdir().expect("tempdir should be created");
        let project_dir = tempdir().expect("tempdir should be created");
        let player_path = project_dir.path().join("Assets/Scripts/Player.cs");
        fs::create_dir_all(
            player_path
                .parent()
                .expect("player path should have parent directory"),
        )
        .expect("assets/scripts dir should be created");
        fs::write(
            &player_path,
            "public class Player { public void Move() {} }\n",
        )
        .expect("player fixture should be written");

        setup_fake_lsp_server(tools_dir.path());
        let _tools = EnvVarGuard::set(
            "UNITY_CLI_TOOLS_ROOT",
            tools_dir
                .path()
                .to_str()
                .expect("tools root path should be valid UTF-8"),
        );
        let _uri = EnvVarGuard::set(
            "FAKE_LSP_PLAYER_URI",
            &file_uri(&player_path, true).expect("file URI should convert"),
        );
        let _out = EnvVarGuard::set(
            "FAKE_LSP_OUTPUT_PATH",
            project_dir
                .path()
                .join("Library/cache/index.json")
                .to_str()
                .expect("output path should be valid UTF-8"),
        );

        let params = json!({
            "relative":"Assets/Scripts/Player.cs",
            "namePath":"Player/Move",
            "newName":"Run",
            "body":"{ return; }",
            "text":"public void Added() {}",
            "newText":"public class Player {}",
            "apply": true
        });

        let rename = execute_direct("rename_symbol", &params, project_dir.path())
            .expect("rename_symbol should succeed");
        assert_eq!(rename["backend"], "lsp");
        assert_eq!(rename["success"], true);

        let replace = execute_direct("replace_symbol_body", &params, project_dir.path())
            .expect("replace_symbol_body should succeed");
        assert_eq!(replace["backend"], "lsp");

        let before = execute_direct("insert_before_symbol", &params, project_dir.path())
            .expect("insert_before_symbol should succeed");
        assert_eq!(before["backend"], "lsp");

        let after = execute_direct("insert_after_symbol", &params, project_dir.path())
            .expect("insert_after_symbol should succeed");
        assert_eq!(after["backend"], "lsp");

        let remove = execute_direct("remove_symbol", &params, project_dir.path())
            .expect("remove_symbol should succeed");
        assert_eq!(remove["backend"], "lsp");
        assert_eq!(remove["changedSymbols"], json!(["Player/Move"]));

        let validate = execute_direct("validate_text_edits", &params, project_dir.path())
            .expect("validate_text_edits should succeed");
        assert_eq!(validate["backend"], "lsp");
        assert_eq!(validate["success"], true);
        assert!(validate["diagnostics"].is_array());

        let write = execute_direct("write_csharp_file", &params, project_dir.path())
            .expect("write_csharp_file should succeed");
        assert_eq!(write["backend"], "lsp");
        assert_eq!(write["success"], true);

        let create = execute_direct(
            "create_csharp_file",
            &json!({
                "relative":"Assets/Scripts/Created.cs",
                "text":"public class Created {}",
                "apply": true
            }),
            project_dir.path(),
        )
        .expect("create_csharp_file should succeed");
        assert_eq!(create["backend"], "lsp");
        assert_eq!(create["changedFiles"], json!(["Assets/Scripts/Created.cs"]));

        let apply_many = execute_direct(
            "apply_csharp_edits",
            &json!({
                "files": [{
                    "relative":"Assets/Scripts/Player.cs",
                    "newText":"public class Player {}"
                }],
                "apply": true
            }),
            project_dir.path(),
        )
        .expect("apply_csharp_edits should succeed");
        assert_eq!(apply_many["backend"], "lsp");
        assert_eq!(apply_many["success"], true);

        reset_cached_session();
    }

    #[cfg(unix)]
    #[test]
    fn maybe_execute_mode_gate_and_tool_filter_behave_as_expected() {
        let _guard = env_lock().lock().expect("lock should succeed");
        let root = tempdir().expect("tempdir should be created");
        let tools = tempdir().expect("tempdir should be created");
        setup_fake_lsp_server(tools.path());
        let _tools = EnvVarGuard::set(
            "UNITY_CLI_TOOLS_ROOT",
            tools
                .path()
                .to_str()
                .expect("tools root path should be valid UTF-8"),
        );
        let _skip_updates = EnvVarGuard::set("UNITY_CLI_TEST_SKIP_MANAGED_UPDATE", "1");
        let params = json!({"path":"Assets/Scripts/Player.cs"});

        std::env::set_var("UNITY_CLI_LSP_MODE", "off");
        assert!(maybe_execute("get_symbols", &params, root.path()).is_none());

        std::env::set_var("UNITY_CLI_LSP_MODE", "auto");
        assert!(maybe_execute("unsupported_tool", &params, root.path()).is_none());

        std::env::set_var("UNITY_CLI_LSP_MODE", "required");
        let required_result = maybe_execute("get_symbols", &params, root.path());
        assert!(required_result.is_some());
        assert!(required_result
            .expect("required mode should return result")
            .is_err());

        std::env::remove_var("UNITY_CLI_LSP_MODE");
    }

    #[cfg(unix)]
    #[test]
    fn lsp_mode_defaults_to_auto_when_unset() {
        let _guard = env_lock().lock().expect("lock should succeed");
        let _mode = EnvVarGuard::set("UNITY_CLI_LSP_MODE", "");
        assert_eq!(lsp_mode(), LspMode::Auto);
        std::env::remove_var("UNITY_CLI_LSP_MODE");
        assert_eq!(lsp_mode(), LspMode::Auto);
        std::env::set_var("UNITY_CLI_LSP_MODE", "OFF");
        assert_eq!(lsp_mode(), LspMode::Off);
        std::env::set_var("UNITY_CLI_LSP_MODE", "Required");
        assert_eq!(lsp_mode(), LspMode::Required);
        std::env::set_var("UNITY_CLI_LSP_MODE", "auto");
        assert_eq!(lsp_mode(), LspMode::Auto);
        std::env::set_var("UNITY_CLI_LSP_MODE", "bogus");
        assert_eq!(lsp_mode(), LspMode::Off);
    }

    #[cfg(unix)]
    #[test]
    fn auto_timeout_uses_env_override_and_default() {
        let _guard = env_lock().lock().expect("lock should succeed");
        let _timeout = EnvVarGuard::set("UNITY_CLI_LSP_AUTO_TIMEOUT_MS", "250");
        assert_eq!(auto_timeout(), Duration::from_millis(250));
        std::env::set_var("UNITY_CLI_LSP_AUTO_TIMEOUT_MS", "0");
        assert_eq!(auto_timeout(), Duration::from_millis(10_000));
        std::env::set_var("UNITY_CLI_LSP_AUTO_TIMEOUT_MS", "nope");
        assert_eq!(auto_timeout(), Duration::from_millis(10_000));
        std::env::remove_var("UNITY_CLI_LSP_AUTO_TIMEOUT_MS");
        assert_eq!(auto_timeout(), Duration::from_millis(10_000));
    }

    #[cfg(unix)]
    #[test]
    fn run_with_timeout_returns_value_or_times_out() {
        let fast = run_with_timeout(Duration::from_secs(5), || Ok(json!({"ok": true})));
        assert_eq!(fast.expect("fast call should succeed")["ok"], true);

        let failing = run_with_timeout(Duration::from_secs(5), || Err(anyhow!("boom")));
        let fallback = failing.expect_err("failing call should fall back");
        assert_eq!(fallback.reason, "lsp_unavailable");
        assert!(fallback.detail.contains("boom"));

        let slow = run_with_timeout(Duration::from_millis(50), || {
            std::thread::sleep(Duration::from_millis(500));
            Ok(json!({}))
        });
        let fallback = slow.expect_err("slow call should time out");
        assert_eq!(fallback.reason, "lsp_timeout");
        assert!(fallback.detail.contains("50ms"));
    }

    #[cfg(unix)]
    #[test]
    fn route_search_falls_back_to_index_with_reason() {
        let _guard = env_lock().lock().expect("lock should succeed");
        let root = tempdir().expect("tempdir should be created");
        let tools = tempdir().expect("tempdir should be created");
        let _tools = EnvVarGuard::set(
            "UNITY_CLI_TOOLS_ROOT",
            tools
                .path()
                .to_str()
                .expect("tools root path should be valid UTF-8"),
        );
        let _skip_updates = EnvVarGuard::set("UNITY_CLI_TEST_SKIP_MANAGED_UPDATE", "1");
        let _mode = EnvVarGuard::set("UNITY_CLI_LSP_MODE", "off");
        let params = json!({"path":"Assets/Scripts/Player.cs"});

        let SearchRoute::Index(off) = route_search("get_symbols", &params, root.path()) else {
            panic!("off mode should use the index");
        };
        assert_eq!(off.reason, "lsp_disabled");
        let mut annotated = json!({"success": true});
        off.annotate(&mut annotated);
        assert_eq!(annotated["backend"], "index");
        assert_eq!(annotated["fallbackReason"], "lsp_disabled");
        assert!(annotated["fallbackDetail"]
            .as_str()
            .expect("detail should be a string")
            .contains("UNITY_CLI_LSP_MODE=off"));

        // Default (unset) mode without an installed LSP falls back immediately and
        // requests a background install exactly once per marker lifetime.
        std::env::remove_var("UNITY_CLI_LSP_MODE");
        let SearchRoute::Index(missing) = route_search("find_symbol", &params, root.path()) else {
            panic!("auto mode without LSP should use the index");
        };
        assert_eq!(missing.reason, "lsp_not_installed");
        let marker = super::auto_install_marker().expect("marker path should resolve");
        assert!(marker.exists(), "background install should be requested");
        let first_stamp = fs::read_to_string(&marker).expect("marker should be readable");
        let SearchRoute::Index(again) = route_search("find_symbol", &params, root.path()) else {
            panic!("auto mode without LSP should use the index");
        };
        assert_eq!(again.reason, "lsp_not_installed");
        assert_eq!(
            fs::read_to_string(&marker).expect("marker should be readable"),
            first_stamp,
            "a fresh marker must not re-request the install"
        );

        // Installed LSP whose daemon cannot start falls back with the error.
        setup_fake_lsp_server(tools.path());
        let _timeout = EnvVarGuard::set("UNITY_CLI_LSP_AUTO_TIMEOUT_MS", "20000");
        let SearchRoute::Index(unavailable) = route_search("find_refs", &params, root.path())
        else {
            panic!("auto mode with a broken daemon should use the index");
        };
        assert_eq!(unavailable.reason, "lsp_unavailable");

        // Required mode keeps surfacing the LSP error instead of falling back.
        std::env::set_var("UNITY_CLI_LSP_MODE", "required");
        let SearchRoute::Lsp(result) = route_search("find_refs", &params, root.path()) else {
            panic!("required mode should not fall back");
        };
        assert!(result.is_err());
    }

    #[cfg(unix)]
    #[test]
    fn write_tools_keep_direct_session_default_when_mode_is_unset() {
        use std::io::{BufRead, Write as _};

        let _guard = env_lock().lock().expect("lock should succeed");
        let root = tempdir().expect("tempdir should be created");
        let tools = tempdir().expect("tempdir should be created");
        setup_fake_lsp_server(tools.path());
        let _tools = EnvVarGuard::set(
            "UNITY_CLI_TOOLS_ROOT",
            tools
                .path()
                .to_str()
                .expect("tools root path should be valid UTF-8"),
        );
        let _skip_updates = EnvVarGuard::set("UNITY_CLI_TEST_SKIP_MANAGED_UPDATE", "1");
        let _mode = EnvVarGuard::set("UNITY_CLI_LSP_MODE", "");

        // A fake lspd that answers exactly one request proves which path ran.
        let socket = crate::daemon::runtime::DaemonRuntimePaths::new("lspd")
            .and_then(|paths| paths.socket_file())
            .expect("lspd socket path should resolve");
        fs::create_dir_all(socket.parent().expect("socket should have a parent"))
            .expect("socket parent should be created");
        let _ = fs::remove_file(&socket);
        let listener =
            std::os::unix::net::UnixListener::bind(&socket).expect("fake lspd should bind");
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("fake lspd should accept");
            let mut line = String::new();
            BufReader::new(stream.try_clone().expect("stream should clone"))
                .read_line(&mut line)
                .expect("request should be readable");
            stream
                .write_all(b"{\"ok\":true,\"result\":{\"via\":\"lspd\"}}\n")
                .expect("response should be written");
        });

        let params = json!({"relative":"Assets/Scripts/Player.cs","newText":"class P {}"});
        for unset in ["", "  "] {
            std::env::set_var("UNITY_CLI_LSP_MODE", unset);
            assert!(
                maybe_execute("write_csharp_file", &params, root.path()).is_none(),
                "unset mode must leave writes on the direct LSP session"
            );
        }
        std::env::remove_var("UNITY_CLI_LSP_MODE");
        assert!(maybe_execute("write_csharp_file", &params, root.path()).is_none());

        std::env::set_var("UNITY_CLI_LSP_MODE", "auto");
        let via_daemon = maybe_execute("write_csharp_file", &params, root.path())
            .expect("explicit auto should use lspd")
            .expect("fake lspd should answer");
        assert_eq!(via_daemon["via"], "lspd");
        server.join().expect("fake lspd should finish");
        let _ = fs::remove_file(&socket);
    }
}
