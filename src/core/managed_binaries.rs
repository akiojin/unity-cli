use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use ureq::{http, Agent, Body};

use crate::core::editor_prefs;

const DOWNLOAD_TIMEOUT_SECS: u64 = 30;
const HTTP_MAX_ATTEMPTS: usize = 3;
const HTTP_RETRY_BASE_DELAY_MILLIS: u64 = 250;
const USER_AGENT_VALUE: &str = "unity-cli";
const GITHUB_TOKEN_ENV_VARS: &[&str] = &["GITHUB_TOKEN", "GH_TOKEN"];
const CHECKSUMS_NAME: &str = "SHA256SUMS";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManagedBinary {
    CSharpLsp,
    UnityCli,
}

#[derive(Debug, Clone)]
pub struct ManagedBinaryStatus {
    pub managed_binary: ManagedBinary,
    pub rid: &'static str,
    pub binary_path: PathBuf,
    pub binary_exists: bool,
    pub local_version: Option<String>,
    pub latest: Option<LatestVersion>,
    pub latest_error: Option<String>,
    pub update_available: bool,
}

#[derive(Debug, Clone)]
pub struct LatestVersion {
    pub repo: String,
    pub tag: String,
    pub version: String,
}

#[derive(Debug, Clone)]
struct ManagedBinarySpec {
    key: &'static str,
    install_subdir: &'static str,
    manifest_name: &'static str,
    executable_name: &'static str,
    repos: &'static [&'static str],
}

#[derive(Debug, Deserialize)]
struct ReleaseInfo {
    tag_name: String,
}

#[derive(Debug, Deserialize)]
struct ReleaseManifest {
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    assets: HashMap<String, ReleaseAsset>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ReleaseAsset {
    pub(crate) url: String,
    pub(crate) sha256: String,
}

#[derive(Debug, Clone)]
pub(crate) struct LatestRelease {
    pub(crate) repo: String,
    pub(crate) tag: String,
    pub(crate) version: String,
    pub(crate) asset: ReleaseAsset,
}

impl ManagedBinary {
    fn spec(self) -> ManagedBinarySpec {
        match self {
            Self::CSharpLsp => ManagedBinarySpec {
                key: "csharp-lsp",
                install_subdir: "csharp-lsp",
                manifest_name: "csharp-lsp-manifest.json",
                executable_name: if cfg!(target_os = "windows") {
                    "server.exe"
                } else {
                    "server"
                },
                repos: &["akiojin/unity-cli"],
            },
            Self::UnityCli => ManagedBinarySpec {
                key: "unity-cli",
                install_subdir: "unity-cli",
                manifest_name: "unity-cli-manifest.json",
                executable_name: if cfg!(target_os = "windows") {
                    "unity-cli.exe"
                } else {
                    "unity-cli"
                },
                repos: &["akiojin/unity-cli"],
            },
        }
    }
}

impl ManagedBinaryStatus {
    pub fn to_json(&self) -> Value {
        let latest = self.latest.as_ref().map(|latest| {
            json!({
                "repo": latest.repo,
                "tag": latest.tag,
                "version": latest.version
            })
        });

        json!({
            "success": true,
            "managed": true,
            "key": self.managed_binary.spec().key,
            "rid": self.rid,
            "binaryPath": self.binary_path.to_string_lossy().to_string(),
            "managedBinaryPath": self.binary_path.to_string_lossy().to_string(),
            "binaryExists": self.binary_exists,
            "localVersion": self.local_version,
            "latest": latest,
            "latestError": self.latest_error,
            "updateAvailable": self.update_available_json()
        })
    }

    /// `updateAvailable` as reported to callers: `null` when the release lookup
    /// failed, so "could not check" is not mistaken for "up to date".
    pub fn update_available_json(&self) -> Value {
        if self.latest_error.is_some() {
            Value::Null
        } else {
            Value::Bool(self.update_available)
        }
    }
}

pub fn detect_rid() -> &'static str {
    if cfg!(target_os = "windows") {
        if cfg!(target_arch = "aarch64") {
            "win-arm64"
        } else {
            "win-x64"
        }
    } else if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") {
            "osx-arm64"
        } else {
            "osx-x64"
        }
    } else if cfg!(target_arch = "aarch64") {
        "linux-arm64"
    } else {
        "linux-x64"
    }
}

#[cfg(test)]
pub fn executable_name() -> &'static str {
    ManagedBinary::CSharpLsp.spec().executable_name
}

pub fn tools_root() -> Result<PathBuf> {
    env::var("UNITY_CLI_TOOLS_ROOT")
        .ok()
        .map(|root| PathBuf::from(root.trim()))
        .or_else(|| dirs::home_dir().map(|home| home.join(".unity/tools")))
        .ok_or_else(|| anyhow!("Unable to resolve tools root"))
}

pub fn cache_root() -> Result<PathBuf> {
    env::var("UNITY_CLI_CACHE_ROOT")
        .ok()
        .map(|root| PathBuf::from(root.trim()))
        .or_else(|| dirs::home_dir().map(|home| home.join(".unity/cache")))
        .ok_or_else(|| anyhow!("Unable to resolve cache root"))
}

pub fn install_dir() -> Result<PathBuf> {
    install_dir_for(ManagedBinary::CSharpLsp)
}

pub fn binary_path() -> Result<PathBuf> {
    binary_path_for(ManagedBinary::CSharpLsp)
}

#[cfg(test)]
pub fn version_path() -> Result<PathBuf> {
    version_path_for(ManagedBinary::CSharpLsp)
}

#[cfg(test)]
pub fn read_local_version() -> Option<String> {
    read_local_version_for(ManagedBinary::CSharpLsp)
}

pub fn cli_install_latest(force_download: bool) -> Result<Value> {
    Ok(install_latest_for(ManagedBinary::UnityCli, force_download)?.to_json())
}

pub fn cli_doctor() -> Result<Value> {
    let mut report = doctor_for(ManagedBinary::UnityCli)?.to_json();
    report["autoUpdate"] = auto_update_setting().to_json();
    Ok(report)
}

pub fn cli_status() -> Result<ManagedBinaryStatus> {
    inspect_for(ManagedBinary::UnityCli)
}

pub fn lsp_status() -> Result<ManagedBinaryStatus> {
    inspect_for(ManagedBinary::CSharpLsp)
}

pub fn ensure_latest_cli_for_daemon() -> Result<ManagedBinaryStatus> {
    ensure_latest_for(ManagedBinary::UnityCli, false, true)
}

pub fn ensure_latest_lsp_for_daemon() -> Result<ManagedBinaryStatus> {
    ensure_latest_for(ManagedBinary::CSharpLsp, false, true)
}

pub fn lsp_install_latest(force_download: bool) -> Result<ManagedBinaryStatus> {
    install_latest_for(ManagedBinary::CSharpLsp, force_download)
}

pub(crate) fn install_dir_for(managed_binary: ManagedBinary) -> Result<PathBuf> {
    Ok(tools_root()?
        .join(managed_binary.spec().install_subdir)
        .join(detect_rid()))
}

pub(crate) fn binary_path_for(managed_binary: ManagedBinary) -> Result<PathBuf> {
    Ok(install_dir_for(managed_binary)?.join(managed_binary.spec().executable_name))
}

fn version_path_for(managed_binary: ManagedBinary) -> Result<PathBuf> {
    Ok(install_dir_for(managed_binary)?.join("VERSION"))
}

pub(crate) fn read_local_version_for(managed_binary: ManagedBinary) -> Option<String> {
    let path = version_path_for(managed_binary).ok()?;
    fs::read_to_string(path)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

pub fn ensure_local(force_download: bool) -> Result<PathBuf> {
    ensure_local_for(ManagedBinary::CSharpLsp, force_download).map_err(|error| {
        anyhow!("C# LSP installation failed: {error:#}. Run `unity-cli lsp doctor`, then `unity-cli lsp install` and retry the original tool")
    })
}

fn ensure_local_for(managed_binary: ManagedBinary, force_download: bool) -> Result<PathBuf> {
    let path = binary_path_for(managed_binary)?;
    if path.exists() && !force_download {
        return Ok(path);
    }

    let status = install_latest_for(managed_binary, true)?;
    Ok(status.binary_path)
}

pub fn install_latest() -> Result<Value> {
    let result = lsp_install_latest(true);
    match result {
        Ok(status) => {
            finish_lsp_install(None)?;
            Ok(status.to_json())
        }
        Err(error) => {
            let _ = finish_lsp_install(Some(&error));
            Err(error)
        }
    }
}

pub fn doctor() -> Result<Value> {
    let mut value = doctor_for(ManagedBinary::CSharpLsp)?.to_json();
    value["autoInstall"] = auto_install_diagnostic()?;
    Ok(value)
}

pub(crate) const AUTO_INSTALL_MARKER_TTL: Duration = Duration::from_secs(600);

pub(crate) fn auto_install_marker() -> Result<PathBuf> {
    Ok(install_dir()?.join(".auto-install-requested"))
}

/// Persist the child installer result before releasing its request marker. The
/// detached process has no terminal, so doctor must retain the actual failure.
pub(crate) fn finish_lsp_install(error: Option<&anyhow::Error>) -> Result<()> {
    let dir = install_dir()?;
    let error_path = dir.join(".auto-install-error");
    if let Some(error) = error {
        fs::create_dir_all(&dir)?;
        fs::write(&error_path, format!("{error:#}"))?;
    } else if error_path.exists() {
        fs::remove_file(error_path)?;
    }
    let marker = auto_install_marker()?;
    if marker.exists() {
        fs::remove_file(marker)?;
    }
    Ok(())
}

pub(crate) fn auto_install_diagnostic() -> Result<Value> {
    let error = fs::read_to_string(install_dir()?.join(".auto-install-error")).ok();
    let marker = auto_install_marker()?;
    let age = fs::metadata(&marker)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.elapsed().ok());
    let state = if binary_path()?.exists() {
        "installed"
    } else if age.is_some_and(|age| age < AUTO_INSTALL_MARKER_TTL) {
        "installing"
    } else if error.is_some() {
        "failed"
    } else if marker.exists() {
        "stale"
    } else {
        "not_requested"
    };
    Ok(json!({
        "state": state,
        "error": error,
        "recovery": "Run `unity-cli lsp doctor`, then `unity-cli lsp install` and retry the original tool"
    }))
}

fn inspect_for(managed_binary: ManagedBinary) -> Result<ManagedBinaryStatus> {
    let binary_path = binary_path_for(managed_binary)?;
    Ok(ManagedBinaryStatus {
        managed_binary,
        rid: detect_rid(),
        binary_exists: binary_path.exists(),
        local_version: read_local_version_for(managed_binary),
        latest: None,
        latest_error: None,
        update_available: false,
        binary_path,
    })
}

fn doctor_for(managed_binary: ManagedBinary) -> Result<ManagedBinaryStatus> {
    let mut status = inspect_for(managed_binary)?;
    match fetch_latest_release(managed_binary) {
        Ok(latest) => {
            status.update_available =
                status.local_version.as_deref() != Some(latest.version.as_str());
            status.latest = Some(LatestVersion {
                repo: latest.repo,
                tag: latest.tag,
                version: latest.version,
            });
        }
        Err(error) => {
            status.latest_error = Some(error.to_string());
        }
    }
    Ok(status)
}

fn install_latest_for(
    managed_binary: ManagedBinary,
    force_download: bool,
) -> Result<ManagedBinaryStatus> {
    ensure_latest_for(managed_binary, force_download, false)
}

/// Where the effective auto-update setting comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoUpdateSource {
    /// `UNITY_CLI_NO_AUTO_UPDATE=1` in the environment.
    Env,
    /// `EditorPrefs` (Project Settings > Unity CLI Bridge in the Unity Editor).
    EditorPrefs,
    /// Nothing is configured.
    Default,
}

impl AutoUpdateSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Env => "env",
            Self::EditorPrefs => "editorPrefs",
            Self::Default => "default",
        }
    }
}

/// Whether an installed unity-cli may be replaced by a newer release without
/// the user asking for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutoUpdateSetting {
    pub enabled: bool,
    pub source: AutoUpdateSource,
}

impl AutoUpdateSetting {
    pub fn to_json(self) -> Value {
        json!({ "enabled": self.enabled, "source": self.source.as_str() })
    }
}

/// `UNITY_CLI_NO_AUTO_UPDATE=1` in the environment: auto-update is off whatever
/// `EditorPrefs` says.
pub(crate) fn auto_update_disabled_by_env() -> bool {
    std::env::var("UNITY_CLI_NO_AUTO_UPDATE").ok().as_deref() == Some("1")
}

/// The effective setting: the environment variable overrides `EditorPrefs`
/// (`UnityCli.Cli.AutoUpdate`), which overrides the default (on).
pub fn auto_update_setting() -> AutoUpdateSetting {
    if auto_update_disabled_by_env() {
        return AutoUpdateSetting {
            enabled: false,
            source: AutoUpdateSource::Env,
        };
    }
    match editor_prefs::read_bool(editor_prefs::AUTO_UPDATE_KEY) {
        Some(enabled) => AutoUpdateSetting {
            enabled,
            source: AutoUpdateSource::EditorPrefs,
        },
        None => AutoUpdateSetting {
            enabled: true,
            source: AutoUpdateSource::Default,
        },
    }
}

/// Never replace an installed unity-cli with a newer release unless the user
/// asks for it.
pub(crate) fn auto_update_disabled() -> bool {
    !auto_update_setting().enabled
}

/// A release candidate is installed on purpose and pairs with the bridge at
/// its own tag, so auto-update must not replace it with the latest stable
/// release. `unity-cli cli install` still does, on request.
pub(crate) fn is_pinned_build(version: &str) -> bool {
    crate::core::bridge::is_prerelease(version)
}

fn ensure_latest_for(
    managed_binary: ManagedBinary,
    force_download: bool,
    allow_stale_existing: bool,
) -> Result<ManagedBinaryStatus> {
    let mut status = inspect_for(managed_binary)?;
    if should_skip_remote_checks_for_tests() {
        if status.binary_exists || allow_stale_existing {
            return Ok(status);
        }
        return Err(anyhow!(
            "managed {} binary is missing while test remote checks are disabled",
            managed_binary.spec().key
        ));
    }

    // Daemon startup (`unityd start`, `lspd`) honours the same opt-out as
    // `maybe_self_update` and keeps the installed CLI. A missing binary is
    // still installed, since the daemon needs one to run.
    if allow_stale_existing
        && !force_download
        && status.binary_exists
        && managed_binary == ManagedBinary::UnityCli
        && (auto_update_disabled() || is_pinned_build(crate::core::bridge::cli_version()))
    {
        return Ok(status);
    }

    match fetch_latest_release(managed_binary) {
        Ok(latest) => {
            status.update_available =
                status.local_version.as_deref() != Some(latest.version.as_str());
            status.latest = Some(LatestVersion {
                repo: latest.repo.clone(),
                tag: latest.tag.clone(),
                version: latest.version.clone(),
            });
            if force_download || !status.binary_exists || status.update_available {
                download_latest_binary(managed_binary, &latest, &status.binary_path)?;
                status.binary_exists = true;
                status.local_version = Some(latest.version);
                status.update_available = false;
                status.latest_error = None;
            }
            Ok(status)
        }
        Err(error) if allow_stale_existing && status.binary_exists => {
            status.latest_error = Some(error.to_string());
            Ok(status)
        }
        Err(error) => Err(error),
    }
}

pub(crate) fn download_latest_binary(
    managed_binary: ManagedBinary,
    latest: &LatestRelease,
    dest: &Path,
) -> Result<PathBuf> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create install directory: {}", parent.display()))?;
    }

    let tmp = dest.with_extension("download");
    download_to(&latest.asset.url, &tmp)?;
    let actual = sha256_file(&tmp)?;
    if !actual.eq_ignore_ascii_case(&latest.asset.sha256) {
        let _ = fs::remove_file(&tmp);
        return Err(anyhow!(
            "checksum mismatch for downloaded {} binary",
            managed_binary.spec().key
        ));
    }

    replace_file_atomic(&tmp, dest)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = fs::metadata(dest)?.permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(dest, permissions)?;
    }

    write_local_version_for(managed_binary, &latest.version)?;
    Ok(dest.to_path_buf())
}

#[cfg(test)]
fn write_local_version(version: &str) -> Result<()> {
    write_local_version_for(ManagedBinary::CSharpLsp, version)
}

fn write_local_version_for(managed_binary: ManagedBinary, version: &str) -> Result<()> {
    let path = version_path_for(managed_binary)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create VERSION directory: {}", parent.display()))?;
    }
    fs::write(&path, format!("{}\n", version.trim()))
        .with_context(|| format!("Failed to write VERSION marker: {}", path.display()))
}

pub(crate) fn fetch_latest_release(managed_binary: ManagedBinary) -> Result<LatestRelease> {
    let mut errors = Vec::new();
    for repo in managed_binary.spec().repos {
        match fetch_latest_release_for_repo(managed_binary, repo) {
            Ok(release) => return Ok(release),
            Err(error) => errors.push(format!("{repo}: {error}")),
        }
    }

    Err(anyhow!(
        "Failed to fetch {} manifest from known repositories: {}",
        managed_binary.spec().key,
        errors.join(" | ")
    ))
}

fn fetch_latest_release_for_repo(
    managed_binary: ManagedBinary,
    repo: &str,
) -> Result<LatestRelease> {
    let release_url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let release: ReleaseInfo = get_json(&release_url)?;

    let tag = release.tag_name;
    let manifest_url = format!(
        "https://github.com/{repo}/releases/download/{tag}/{}",
        managed_binary.spec().manifest_name
    );

    let manifest: ReleaseManifest = get_json(&manifest_url)?;
    let version = manifest
        .version
        .unwrap_or_else(|| tag.trim_start_matches('v').to_string());
    let asset = manifest
        .assets
        .get(detect_rid())
        .cloned()
        .ok_or_else(|| anyhow!("manifest missing asset for RID: {}", detect_rid()))?;

    // Releases that publish SHA256SUMS must agree with the manifest; older
    // releases without it still rely on the manifest checksum alone.
    let checksums_url =
        format!("https://github.com/{repo}/releases/download/{tag}/{CHECKSUMS_NAME}");
    if let Some(checksums) = get_optional_text(&checksums_url)? {
        let asset_name = format!("{}-{}", managed_binary.spec().key, detect_rid());
        verify_manifest_against_checksums(&asset_name, &asset.sha256, &checksums)?;
    }

    Ok(LatestRelease {
        repo: repo.to_string(),
        tag,
        version,
        asset,
    })
}

fn parse_sha256sums(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter_map(|line| {
            let (hash, name) = line.trim().split_once(char::is_whitespace)?;
            let name = name.trim_start().trim_start_matches('*');
            if hash.is_empty() || name.is_empty() {
                return None;
            }
            Some((name.to_string(), hash.to_ascii_lowercase()))
        })
        .collect()
}

fn verify_manifest_against_checksums(
    asset_name: &str,
    manifest_sha256: &str,
    checksums: &str,
) -> Result<()> {
    let sums = parse_sha256sums(checksums);
    let expected = sums
        .get(asset_name)
        .ok_or_else(|| anyhow!("{CHECKSUMS_NAME} has no entry for {asset_name}"))?;
    if !expected.eq_ignore_ascii_case(manifest_sha256.trim()) {
        return Err(anyhow!(
            "{CHECKSUMS_NAME} checksum for {asset_name} does not match the release manifest"
        ));
    }
    Ok(())
}

fn download_to(url: &str, dest: &Path) -> Result<()> {
    let response = get_response(url)?;
    let mut reader = response.into_body().into_reader();

    let mut file = fs::File::create(dest)
        .with_context(|| format!("Failed to create temporary file: {}", dest.display()))?;
    io::copy(&mut reader, &mut file)
        .with_context(|| format!("Failed to write download: {}", dest.display()))?;
    file.flush()
        .with_context(|| format!("Failed to flush download: {}", dest.display()))?;
    Ok(())
}

fn sha256_file(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path)
        .with_context(|| format!("Failed to open file for checksum: {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 8192];
    loop {
        let read = file
            .read(&mut buffer)
            .with_context(|| format!("Failed to read for checksum: {}", path.display()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>())
}

fn replace_file_atomic(tmp: &Path, dest: &Path) -> Result<()> {
    // tmp is always in the same directory as dest (created via
    // `dest.with_extension("download")`), so rename is an atomic
    // same-filesystem operation that overwrites dest in place.
    // Never delete dest before rename — that risks leaving no binary at all
    // if the process is interrupted.
    #[cfg(windows)]
    {
        if dest.exists() {
            let backup = dest.with_extension("previous");
            if backup.exists() {
                fs::remove_file(&backup).with_context(|| {
                    format!(
                        "Failed to clear backup file before replace: {}",
                        backup.display()
                    )
                })?;
            }

            fs::rename(dest, &backup).with_context(|| {
                format!(
                    "Failed to move existing destination {} to {}",
                    dest.display(),
                    backup.display()
                )
            })?;

            if let Err(error) = fs::rename(tmp, dest) {
                let _ = fs::rename(&backup, dest);
                return Err(error).with_context(|| {
                    format!("Failed to move {} to {}", tmp.display(), dest.display())
                });
            }

            fs::remove_file(&backup).with_context(|| {
                format!(
                    "Failed to remove backup file after replace: {}",
                    backup.display()
                )
            })?;
            return Ok(());
        }
    }

    fs::rename(tmp, dest)
        .with_context(|| format!("Failed to move {} to {}", tmp.display(), dest.display()))
}

fn http_client() -> Result<Agent> {
    let config = Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(DOWNLOAD_TIMEOUT_SECS)))
        .build();
    Ok(Agent::new_with_config(config))
}

fn get_response(url: &str) -> Result<http::Response<Body>> {
    let client = http_client()?;
    let token = github_token_from_env();
    let mut last_error = None;

    for attempt in 1..=HTTP_MAX_ATTEMPTS {
        // Error statuses are handled here rather than by ureq, so the
        // rate-limit headers of a 403/429 are still readable.
        let mut request = client
            .get(url)
            .config()
            .http_status_as_error(false)
            .build()
            .header("User-Agent", USER_AGENT_VALUE);
        if let Some(token) = token.as_deref() {
            request = request.header("Authorization", format!("Bearer {token}"));
        }

        match request.call() {
            Ok(response) if response.status().as_u16() < 400 => return Ok(response),
            Ok(response) => {
                let code = response.status().as_u16();
                let rate_limited = is_rate_limited(code, response.headers());
                let error = if rate_limited {
                    rate_limit_error(code, url, response.headers(), token.is_some())
                } else {
                    anyhow!("HTTP {code} for {url}")
                };
                // An exhausted quota does not recover within the retry delays.
                if attempt < HTTP_MAX_ATTEMPTS && !rate_limited && is_retryable_status(code) {
                    last_error = Some(error);
                    sleep_before_retry(attempt);
                    continue;
                }
                return Err(error);
            }
            Err(e) => {
                let error = anyhow!("Failed to request {url}: {e}");
                if attempt < HTTP_MAX_ATTEMPTS {
                    last_error = Some(error);
                    sleep_before_retry(attempt);
                    continue;
                }
                return Err(error);
            }
        }
    }

    Err(last_error.unwrap_or_else(|| anyhow!("Failed to request {url}: unknown error")))
}

/// GitHub answers an exhausted API quota with 403 (or 429) and
/// `x-ratelimit-remaining: 0`.
fn is_rate_limited(status: u16, headers: &http::HeaderMap) -> bool {
    (status == 403 || status == 429)
        && headers
            .get("x-ratelimit-remaining")
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.trim() == "0")
}

fn rate_limit_error(
    status: u16,
    url: &str,
    headers: &http::HeaderMap,
    authenticated: bool,
) -> anyhow::Error {
    let reset = headers
        .get("x-ratelimit-reset")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<u64>().ok())
        .and_then(|reset| {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .ok()?
                .as_secs();
            Some(reset.saturating_sub(now).div_ceil(60))
        })
        .map(|minutes| format!(", resets in about {minutes} min"))
        .unwrap_or_default();
    let hint = if authenticated {
        "retry after the limit resets"
    } else {
        "set GITHUB_TOKEN or GH_TOKEN to authenticate the request, or retry after the limit resets"
    };
    anyhow!("HTTP {status} for {url}: GitHub API rate limit exceeded{reset}; {hint}")
}

fn is_retryable_status(status: u16) -> bool {
    status == 408 || status == 429 || (500..=599).contains(&status)
}

fn sleep_before_retry(attempt: usize) {
    let backoff_multiplier = 1_u64 << attempt.saturating_sub(1);
    std::thread::sleep(Duration::from_millis(
        HTTP_RETRY_BASE_DELAY_MILLIS * backoff_multiplier,
    ));
}

fn github_token_from_env() -> Option<String> {
    for key in GITHUB_TOKEN_ENV_VARS {
        if let Ok(value) = std::env::var(key) {
            let token = value.trim();
            if !token.is_empty() {
                return Some(token.to_string());
            }
        }
    }
    None
}

fn should_skip_remote_checks_for_tests() -> bool {
    cfg!(test)
        && matches!(
            std::env::var("UNITY_CLI_TEST_SKIP_MANAGED_UPDATE")
                .ok()
                .as_deref(),
            Some("1") | Some("true") | Some("yes")
        )
}

fn get_optional_text(url: &str) -> Result<Option<String>> {
    let client = http_client()?;
    let mut request = client.get(url).header("User-Agent", USER_AGENT_VALUE);
    if let Some(token) = github_token_from_env() {
        request = request.header("Authorization", format!("Bearer {token}"));
    }
    match request.call() {
        Ok(mut response) => response
            .body_mut()
            .read_to_string()
            .map(Some)
            .with_context(|| format!("Failed to read response body: {url}")),
        Err(ureq::Error::StatusCode(404)) => Ok(None),
        Err(_) => get_response(url)?
            .body_mut()
            .read_to_string()
            .map(Some)
            .with_context(|| format!("Failed to read response body: {url}")),
    }
}

fn get_json<T: for<'de> Deserialize<'de>>(url: &str) -> Result<T> {
    let mut response = get_response(url)?;
    response
        .body_mut()
        .read_json::<T>()
        .with_context(|| format!("Failed to parse JSON: {url}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};
    use tempfile::tempdir;

    fn env_lock() -> &'static std::sync::Mutex<()> {
        crate::test_env::env_lock()
    }

    struct EnvVarGuard {
        key: &'static str,
        previous: Option<String>,
    }

    impl EnvVarGuard {
        fn set(key: &'static str, value: &str) -> Self {
            let previous = std::env::var(key).ok();
            std::env::set_var(key, value);
            Self { key, previous }
        }

        fn unset(key: &'static str) -> Self {
            let previous = std::env::var(key).ok();
            std::env::remove_var(key);
            Self { key, previous }
        }
    }

    impl Drop for EnvVarGuard {
        fn drop(&mut self) {
            if let Some(value) = &self.previous {
                std::env::set_var(self.key, value);
            } else {
                std::env::remove_var(self.key);
            }
        }
    }

    fn unique_temp_path(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::from_secs(0))
            .as_nanos();
        std::env::temp_dir().join(format!("unity-cli-lsp-manager-{label}-{nanos}"))
    }

    fn run_http_server_once(status: &str, body: &str) -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("listener should bind");
        let port = listener
            .local_addr()
            .expect("listener should expose local addr")
            .port();
        let status_line = status.to_string();
        let body_text = body.to_string();
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept should succeed");
            let mut buf = [0_u8; 1024];
            let _ = stream.read(&mut buf);
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n{body}",
                status = status_line,
                len = body_text.len(),
                body = body_text
            );
            stream
                .write_all(response.as_bytes())
                .expect("response write should succeed");
            stream.flush().expect("response flush should succeed");
        });
        (format!("http://127.0.0.1:{port}/"), handle)
    }

    fn run_http_server_once_with_request_capture(
        status: &str,
        body: &str,
    ) -> (String, Arc<Mutex<String>>, thread::JoinHandle<()>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("listener should bind");
        let port = listener
            .local_addr()
            .expect("listener should expose local addr")
            .port();
        let status_line = status.to_string();
        let body_text = body.to_string();
        let captured = Arc::new(Mutex::new(String::new()));
        let captured_for_thread = Arc::clone(&captured);
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept should succeed");
            let mut buf = [0_u8; 4096];
            let len = stream.read(&mut buf).unwrap_or_default();
            let request = String::from_utf8_lossy(&buf[..len]).to_string();
            *captured_for_thread.lock().expect("request buffer lock") = request;
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n{body}",
                status = status_line,
                len = body_text.len(),
                body = body_text
            );
            stream
                .write_all(response.as_bytes())
                .expect("response write should succeed");
            stream.flush().expect("response flush should succeed");
        });
        (format!("http://127.0.0.1:{port}/"), captured, handle)
    }

    fn run_http_server_sequence(
        responses: &[(&str, &str)],
    ) -> (String, Arc<Mutex<usize>>, thread::JoinHandle<()>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("listener should bind");
        let port = listener
            .local_addr()
            .expect("listener should expose local addr")
            .port();
        let request_count = Arc::new(Mutex::new(0_usize));
        let request_count_for_thread = Arc::clone(&request_count);
        let responses = responses
            .iter()
            .map(|(status, body)| ((*status).to_string(), (*body).to_string()))
            .collect::<Vec<_>>();
        let handle = thread::spawn(move || {
            for (status, body) in responses {
                let (mut stream, _) = listener.accept().expect("accept should succeed");
                let mut buf = [0_u8; 1024];
                let _ = stream.read(&mut buf);
                *request_count_for_thread
                    .lock()
                    .expect("request count lock should succeed") += 1;
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n{body}",
                    len = body.len()
                );
                stream
                    .write_all(response.as_bytes())
                    .expect("response write should succeed");
                stream.flush().expect("response flush should succeed");
            }
        });
        (format!("http://127.0.0.1:{port}/"), request_count, handle)
    }

    #[test]
    fn tools_root_prefers_unity_cli_tools_root_env() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let root = unique_temp_path("tools-root");
        let root_with_spaces = format!("  {}  ", root.display());
        let _env = EnvVarGuard::set("UNITY_CLI_TOOLS_ROOT", &root_with_spaces);
        let resolved = tools_root().expect("tools root should resolve");
        assert_eq!(resolved, root);
    }

    #[test]
    fn cache_root_prefers_unity_cli_cache_root_env() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let root = unique_temp_path("cache-root");
        let root_with_spaces = format!("  {}  ", root.display());
        let _env = EnvVarGuard::set("UNITY_CLI_CACHE_ROOT", &root_with_spaces);
        let resolved = cache_root().expect("cache root should resolve");
        assert_eq!(resolved, root);
    }

    #[test]
    fn cache_root_falls_back_to_home_unity_cache() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let previous = env::var("UNITY_CLI_CACHE_ROOT").ok();
        env::remove_var("UNITY_CLI_CACHE_ROOT");
        let resolved = cache_root().expect("cache root should resolve");
        if let Some(home) = dirs::home_dir() {
            assert_eq!(resolved, home.join(".unity/cache"));
        }
        if let Some(value) = previous {
            env::set_var("UNITY_CLI_CACHE_ROOT", value);
        }
    }

    #[test]
    fn tools_root_falls_back_to_home_unity_tools_when_env_unset() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let previous = env::var("UNITY_CLI_TOOLS_ROOT").ok();
        env::remove_var("UNITY_CLI_TOOLS_ROOT");
        let resolved = tools_root().expect("tools root should resolve");
        if let Some(home) = dirs::home_dir() {
            assert_eq!(resolved, home.join(".unity/tools"));
        }
        if let Some(value) = previous {
            env::set_var("UNITY_CLI_TOOLS_ROOT", value);
        }
    }

    #[test]
    fn detect_rid_returns_known_target_triple() {
        let rid = detect_rid();
        assert!(matches!(
            rid,
            "win-x64" | "win-arm64" | "osx-x64" | "osx-arm64" | "linux-x64" | "linux-arm64"
        ));
    }

    #[test]
    fn background_install_diagnostic_tracks_failure_staleness_and_recovery() {
        let lock = env_lock().lock().unwrap_or_else(|p| p.into_inner());
        let _environment = crate::test_env::TestEnvironment::new(&lock);
        assert_eq!(auto_install_diagnostic().unwrap()["state"], "not_requested");
        let dir = install_dir().unwrap();
        fs::create_dir_all(&dir).unwrap();
        let marker = auto_install_marker().unwrap();
        fs::write(&marker, "pending").unwrap();
        assert_eq!(auto_install_diagnostic().unwrap()["state"], "installing");
        fs::File::options()
            .write(true)
            .open(&marker)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(UNIX_EPOCH))
            .unwrap();
        assert_eq!(auto_install_diagnostic().unwrap()["state"], "stale");
        finish_lsp_install(Some(&anyhow!("download failed: connection refused"))).unwrap();
        assert!(!marker.exists());
        let diagnostic = auto_install_diagnostic().unwrap();
        assert_eq!(diagnostic["state"], "failed");
        assert_eq!(diagnostic["error"], "download failed: connection refused");
        assert!(diagnostic["recovery"]
            .as_str()
            .unwrap()
            .contains("unity-cli lsp install"));

        fs::write(binary_path().unwrap(), "installed").unwrap();
        finish_lsp_install(None).unwrap();
        let recovered = auto_install_diagnostic().unwrap();
        assert_eq!(recovered["state"], "installed");
        assert!(recovered["error"].is_null());
        assert!(!marker.exists());
    }

    #[test]
    fn write_and_read_local_version_round_trip() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let dir = unique_temp_path("version-roundtrip");
        fs::create_dir_all(&dir).expect("temp tools root should be creatable");
        let _env = EnvVarGuard::set(
            "UNITY_CLI_TOOLS_ROOT",
            dir.to_str().expect("temp tools root should be valid UTF-8"),
        );

        write_local_version(" 1.2.3 ").expect("version write should succeed");
        assert!(version_path().is_ok(), "version path should resolve");

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn unity_cli_status_uses_managed_install_layout() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let dir = tempdir().expect("tempdir should succeed");
        let _env = EnvVarGuard::set(
            "UNITY_CLI_TOOLS_ROOT",
            dir.path()
                .to_str()
                .expect("tempdir path should be valid UTF-8"),
        );

        let binary = binary_path_for(ManagedBinary::UnityCli).expect("binary path should resolve");
        if let Some(parent) = binary.parent() {
            fs::create_dir_all(parent).expect("binary parent directory should be created");
        }
        fs::write(&binary, b"managed-unity-cli").expect("binary fixture should be writable");
        write_local_version_for(ManagedBinary::UnityCli, "0.3.0")
            .expect("unity-cli version should be writable");

        let status = cli_status().expect("cli status should succeed");
        assert_eq!(status.binary_path, binary);
        assert!(status.binary_exists);
        assert_eq!(status.local_version.as_deref(), Some("0.3.0"));
        let json = status.to_json();
        assert_eq!(json["managed"], true);
        assert_eq!(json["key"], "unity-cli");
        assert_eq!(
            json["managedBinaryPath"].as_str(),
            Some(binary.to_string_lossy().as_ref())
        );
    }

    #[test]
    fn read_local_version_returns_none_for_missing_or_blank_file() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let dir = tempdir().expect("tempdir should succeed");
        let _env = EnvVarGuard::set(
            "UNITY_CLI_TOOLS_ROOT",
            dir.path()
                .to_str()
                .expect("tempdir path should be valid UTF-8"),
        );

        assert!(read_local_version().is_none());

        let version_file = version_path().expect("version path should resolve");
        if let Some(parent) = version_file.parent() {
            fs::create_dir_all(parent).expect("version parent directory should be created");
        }
        fs::write(&version_file, "\n").expect("blank version marker should be writable");
        assert!(read_local_version().is_none());
    }

    #[test]
    fn ensure_local_uses_existing_binary_without_download() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let dir = tempdir().expect("tempdir should succeed");
        let _env = EnvVarGuard::set(
            "UNITY_CLI_TOOLS_ROOT",
            dir.path()
                .to_str()
                .expect("tempdir path should be valid UTF-8"),
        );

        let binary = binary_path().expect("binary path should resolve");
        if let Some(parent) = binary.parent() {
            fs::create_dir_all(parent).expect("binary parent directory should be created");
        }
        fs::write(&binary, b"already-installed").expect("binary fixture should be writable");

        let resolved = ensure_local(false).expect("existing binary should be reused");
        assert_eq!(resolved, binary);
    }

    #[test]
    fn ensure_latest_for_can_skip_remote_checks_in_tests() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let dir = tempdir().expect("tempdir should succeed");
        let _env = EnvVarGuard::set(
            "UNITY_CLI_TOOLS_ROOT",
            dir.path()
                .to_str()
                .expect("tempdir path should be valid UTF-8"),
        );
        let _skip = EnvVarGuard::set("UNITY_CLI_TEST_SKIP_MANAGED_UPDATE", "1");

        let binary =
            binary_path_for(ManagedBinary::UnityCli).expect("unity-cli binary path should resolve");
        if let Some(parent) = binary.parent() {
            fs::create_dir_all(parent).expect("binary parent directory should be created");
        }
        fs::write(&binary, b"managed-unity-cli").expect("binary fixture should be writable");

        let status = ensure_latest_for(ManagedBinary::UnityCli, false, true)
            .expect("skip flag should avoid remote fetch");
        assert_eq!(status.binary_path, binary);
        assert!(status.binary_exists);
        assert!(status.latest.is_none());
    }

    #[test]
    fn auto_update_is_on_by_default() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let _env = EnvVarGuard::unset("UNITY_CLI_NO_AUTO_UPDATE");
        let setting = auto_update_setting();
        assert!(setting.enabled);
        assert_eq!(setting.source, AutoUpdateSource::Default);
        assert!(!auto_update_disabled());
    }

    #[test]
    fn auto_update_follows_editor_prefs() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let _env = EnvVarGuard::unset("UNITY_CLI_NO_AUTO_UPDATE");
        {
            let _pref = editor_prefs::test_support::set(editor_prefs::AUTO_UPDATE_KEY, false);
            let setting = auto_update_setting();
            assert!(!setting.enabled);
            assert_eq!(setting.source, AutoUpdateSource::EditorPrefs);
            assert!(auto_update_disabled());
            assert_eq!(
                setting.to_json(),
                json!({ "enabled": false, "source": "editorPrefs" })
            );
        }
        let _pref = editor_prefs::test_support::set(editor_prefs::AUTO_UPDATE_KEY, true);
        let setting = auto_update_setting();
        assert!(setting.enabled);
        assert_eq!(setting.source, AutoUpdateSource::EditorPrefs);
    }

    #[test]
    fn auto_update_env_opt_out_overrides_editor_prefs() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let _env = EnvVarGuard::set("UNITY_CLI_NO_AUTO_UPDATE", "1");
        let _pref = editor_prefs::test_support::set(editor_prefs::AUTO_UPDATE_KEY, true);
        let setting = auto_update_setting();
        assert!(!setting.enabled);
        assert_eq!(setting.source, AutoUpdateSource::Env);
    }

    #[test]
    fn auto_update_env_other_than_one_does_not_override_editor_prefs() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let _env = EnvVarGuard::set("UNITY_CLI_NO_AUTO_UPDATE", "0");
        let _pref = editor_prefs::test_support::set(editor_prefs::AUTO_UPDATE_KEY, false);
        let setting = auto_update_setting();
        assert!(!setting.enabled);
        assert_eq!(setting.source, AutoUpdateSource::EditorPrefs);
    }

    #[test]
    fn daemon_startup_keeps_installed_cli_when_auto_update_disabled_in_editor_prefs() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let dir = tempdir().expect("tempdir should succeed");
        let _env = EnvVarGuard::set(
            "UNITY_CLI_TOOLS_ROOT",
            dir.path()
                .to_str()
                .expect("tempdir path should be valid UTF-8"),
        );
        // Exercise the real code path, not the test-only skip.
        let _skip = EnvVarGuard::set("UNITY_CLI_TEST_SKIP_MANAGED_UPDATE", "0");
        let _no_env = EnvVarGuard::unset("UNITY_CLI_NO_AUTO_UPDATE");
        let _pref = editor_prefs::test_support::set(editor_prefs::AUTO_UPDATE_KEY, false);

        let binary =
            binary_path_for(ManagedBinary::UnityCli).expect("unity-cli binary path should resolve");
        if let Some(parent) = binary.parent() {
            fs::create_dir_all(parent).expect("binary parent directory should be created");
        }
        fs::write(&binary, b"source-build").expect("binary fixture should be writable");
        write_local_version_for(ManagedBinary::UnityCli, "0.0.0-local")
            .expect("VERSION fixture should be writable");

        let status =
            ensure_latest_cli_for_daemon().expect("opt-out should keep the installed binary");
        assert!(status.binary_exists);
        // No release lookup at all: neither a result nor a lookup error.
        assert!(status.latest.is_none());
        assert!(status.latest_error.is_none());
    }

    #[test]
    fn daemon_startup_keeps_installed_cli_when_auto_update_disabled() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let dir = tempdir().expect("tempdir should succeed");
        let _env = EnvVarGuard::set(
            "UNITY_CLI_TOOLS_ROOT",
            dir.path()
                .to_str()
                .expect("tempdir path should be valid UTF-8"),
        );
        // Exercise the real code path, not the test-only skip.
        let _skip = EnvVarGuard::set("UNITY_CLI_TEST_SKIP_MANAGED_UPDATE", "0");
        let _opt_out = EnvVarGuard::set("UNITY_CLI_NO_AUTO_UPDATE", "1");

        let binary =
            binary_path_for(ManagedBinary::UnityCli).expect("unity-cli binary path should resolve");
        if let Some(parent) = binary.parent() {
            fs::create_dir_all(parent).expect("binary parent directory should be created");
        }
        fs::write(&binary, b"source-build").expect("binary fixture should be writable");
        // A VERSION that can never match a release, so an update would be due.
        write_local_version_for(ManagedBinary::UnityCli, "0.0.0-local")
            .expect("VERSION fixture should be writable");

        let status =
            ensure_latest_cli_for_daemon().expect("opt-out should keep the installed binary");
        assert_eq!(status.binary_path, binary);
        assert!(status.binary_exists);
        // No release lookup at all: neither a result nor a lookup error.
        assert!(status.latest.is_none());
        assert!(status.latest_error.is_none());
        assert_eq!(
            fs::read(&binary).expect("binary should be readable"),
            b"source-build"
        );
        assert_eq!(
            read_local_version_for(ManagedBinary::UnityCli).as_deref(),
            Some("0.0.0-local")
        );
    }

    #[test]
    fn sha256_file_matches_known_hash() {
        let dir = tempdir().expect("tempdir should succeed");
        let path = dir.path().join("payload.bin");
        fs::write(&path, b"abc").expect("payload write should succeed");

        let digest = sha256_file(&path).expect("checksum should be computed");
        assert_eq!(
            digest,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn replace_file_atomic_overwrites_destination() {
        let dir = tempdir().expect("tempdir should succeed");
        let tmp = dir.path().join("server.tmp");
        let dest = dir.path().join("server.bin");

        fs::write(&tmp, b"new-binary").expect("tmp write should succeed");
        fs::write(&dest, b"old-binary").expect("dest write should succeed");

        replace_file_atomic(&tmp, &dest).expect("atomic replace should succeed");

        let content = fs::read(&dest).expect("dest read should succeed");
        assert_eq!(content, b"new-binary");
        assert!(!tmp.exists());
    }

    #[test]
    fn get_response_reports_http_status_errors() {
        let (url, _request_count, handle) = run_http_server_sequence(&[
            ("500 Internal Server Error", "{\"ok\":false}"),
            ("500 Internal Server Error", "{\"ok\":false}"),
            ("500 Internal Server Error", "{\"ok\":false}"),
        ]);
        let error = get_response(&url).expect_err("HTTP 500 should fail");
        handle.join().expect("server thread should complete");
        assert!(error.to_string().contains("HTTP 500"));
    }

    #[test]
    fn get_response_includes_authorization_header() {
        let token = "ghs_test_token";
        let (url, captured_request, handle) =
            run_http_server_once_with_request_capture("200 OK", "{\"tag_name\":\"v1.2.3\"}");
        let _guard = EnvVarGuard::set("GITHUB_TOKEN", token);

        let _ = get_response(&url).expect("authorized request should succeed");
        handle.join().expect("server thread should complete");
        let request = captured_request.lock().expect("request lock");
        let request_lower = request.to_lowercase();
        assert!(request_lower.contains(&format!("authorization: bearer {token}")));
    }

    #[test]
    fn get_response_explains_exhausted_rate_limit_without_retrying() {
        let _guard = env_lock().lock().unwrap_or_else(|p| p.into_inner());
        let _no_token = EnvVarGuard::unset("GITHUB_TOKEN");
        let _no_gh_token = EnvVarGuard::unset("GH_TOKEN");
        // A single-response server: a retry would fail to connect and change the error.
        let (url, handle) = run_http_server_once(
            "403 Forbidden
x-ratelimit-remaining: 0
x-ratelimit-reset: 0",
            "{\"message\":\"API rate limit exceeded\"}",
        );
        let error = get_response(&url).expect_err("rate-limited request should fail");
        handle.join().expect("server thread should complete");
        let message = error.to_string();
        assert!(message.contains("HTTP 403"), "{message}");
        assert!(message.contains("rate limit exceeded"), "{message}");
        assert!(message.contains("GITHUB_TOKEN"), "{message}");
    }

    #[test]
    fn plain_forbidden_is_not_reported_as_rate_limit() {
        let (url, handle) = run_http_server_once("403 Forbidden", "{\"message\":\"forbidden\"}");
        let error = get_response(&url).expect_err("HTTP 403 should fail");
        handle.join().expect("server thread should complete");
        assert_eq!(error.to_string(), format!("HTTP 403 for {url}"));
    }

    #[test]
    fn only_release_candidates_are_pinned_against_auto_update() {
        assert!(is_pinned_build("0.21.1-rc.5"));
        assert!(!is_pinned_build("0.21.1"));
        assert!(!is_pinned_build(crate::core::bridge::cli_version()));
    }

    #[test]
    fn update_available_is_null_when_latest_lookup_failed() {
        let _guard = env_lock().lock().unwrap_or_else(|p| p.into_inner());
        let dir = tempdir().expect("tempdir should succeed");
        let _tools = EnvVarGuard::set("UNITY_CLI_TOOLS_ROOT", dir.path().to_str().unwrap());
        let mut status = lsp_status().expect("lsp status should succeed");
        assert_eq!(status.to_json()["updateAvailable"], json!(false));

        status.latest_error = Some("HTTP 403".to_string());
        let value = status.to_json();
        assert!(value["updateAvailable"].is_null(), "{value}");
        assert_eq!(value["latestError"], json!("HTTP 403"));
    }

    #[test]
    fn get_json_parses_http_body() {
        let (url, handle) = run_http_server_once("200 OK", "{\"tag_name\":\"v1.2.3\"}");
        let release: ReleaseInfo = get_json(&url).expect("JSON payload should parse");
        handle.join().expect("server thread should complete");
        assert_eq!(release.tag_name, "v1.2.3");
    }

    #[test]
    fn get_json_fails_with_status_and_body() {
        let (url, handle) = run_http_server_once("403 Forbidden", "{\"message\":\"forbidden\"}");
        let error = get_json::<ReleaseInfo>(&url).expect_err("HTTP 403 should fail");
        handle.join().expect("server thread should complete");
        assert!(error.to_string().contains("403"));
    }

    fn run_binary_server_once(body: &'static [u8]) -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("listener should bind");
        let port = listener
            .local_addr()
            .expect("listener should expose local addr")
            .port();
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept should succeed");
            let mut buf = [0_u8; 1024];
            let _ = stream.read(&mut buf);
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream
                .write_all(header.as_bytes())
                .expect("header write should succeed");
            stream.write_all(body).expect("body write should succeed");
            stream.flush().expect("response flush should succeed");
        });
        (
            format!("http://127.0.0.1:{port}/unity-cli-osx-arm64"),
            handle,
        )
    }

    fn sha256_hex(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    #[test]
    fn download_latest_binary_rejects_checksum_mismatch_and_keeps_existing_install() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let root = tempdir().expect("tempdir should be created");
        let _env = EnvVarGuard::set("UNITY_CLI_TOOLS_ROOT", &root.path().to_string_lossy());
        let dest = binary_path_for(ManagedBinary::UnityCli).expect("binary path");
        fs::create_dir_all(dest.parent().expect("parent")).expect("install dir");
        fs::write(&dest, b"current binary").expect("existing binary");
        write_local_version_for(ManagedBinary::UnityCli, "1.0.0").expect("VERSION");

        let (url, handle) = run_binary_server_once(b"tampered binary");
        let latest = LatestRelease {
            repo: "akiojin/unity-cli".to_string(),
            tag: "v2.0.0".to_string(),
            version: "2.0.0".to_string(),
            asset: ReleaseAsset {
                url,
                sha256: sha256_hex(b"genuine binary"),
            },
        };

        let error = download_latest_binary(ManagedBinary::UnityCli, &latest, &dest)
            .expect_err("tampered download must not be applied");
        handle.join().expect("server thread should complete");

        assert!(error.to_string().contains("checksum mismatch"));
        assert_eq!(fs::read(&dest).expect("binary"), b"current binary");
        assert_eq!(
            read_local_version_for(ManagedBinary::UnityCli).as_deref(),
            Some("1.0.0")
        );
        assert!(!dest.with_extension("download").exists());
    }

    #[test]
    fn download_latest_binary_applies_matching_checksum() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let root = tempdir().expect("tempdir should be created");
        let _env = EnvVarGuard::set("UNITY_CLI_TOOLS_ROOT", &root.path().to_string_lossy());
        let dest = binary_path_for(ManagedBinary::UnityCli).expect("binary path");

        let (url, handle) = run_binary_server_once(b"genuine binary");
        let latest = LatestRelease {
            repo: "akiojin/unity-cli".to_string(),
            tag: "v2.0.0".to_string(),
            version: "2.0.0".to_string(),
            asset: ReleaseAsset {
                url,
                sha256: sha256_hex(b"genuine binary").to_uppercase(),
            },
        };

        download_latest_binary(ManagedBinary::UnityCli, &latest, &dest)
            .expect("matching download should be applied");
        handle.join().expect("server thread should complete");

        assert_eq!(fs::read(&dest).expect("binary"), b"genuine binary");
        assert_eq!(
            read_local_version_for(ManagedBinary::UnityCli).as_deref(),
            Some("2.0.0")
        );
    }

    #[test]
    fn parse_sha256sums_reads_text_and_binary_mode_entries() {
        let sums = parse_sha256sums(
            "ABCDEF01  unity-cli-osx-arm64\n\n0123abcd *unity-cli-win-x64\nmalformed-line\n",
        );
        assert_eq!(
            sums.get("unity-cli-osx-arm64").map(String::as_str),
            Some("abcdef01")
        );
        assert_eq!(
            sums.get("unity-cli-win-x64").map(String::as_str),
            Some("0123abcd")
        );
        assert_eq!(sums.len(), 2);
    }

    #[test]
    fn verify_manifest_against_checksums_requires_matching_entry() {
        let sums = "aaaa  unity-cli-osx-arm64\nbbbb  unity-cli-linux-x64\n";

        verify_manifest_against_checksums("unity-cli-osx-arm64", "AAAA", sums)
            .expect("matching entry should pass");

        let mismatch = verify_manifest_against_checksums("unity-cli-linux-x64", "cccc", sums)
            .expect_err("manifest/SHA256SUMS disagreement must fail");
        assert!(mismatch.to_string().contains("SHA256SUMS"));

        let missing = verify_manifest_against_checksums("unity-cli-osx-x64", "aaaa", sums)
            .expect_err("missing SHA256SUMS entry must fail");
        assert!(missing.to_string().contains("unity-cli-osx-x64"));
    }

    #[test]
    fn get_optional_text_returns_none_for_not_found() {
        let (url, handle) = run_http_server_once("404 Not Found", "missing");
        let text = get_optional_text(&url).expect("404 should not be an error");
        handle.join().expect("server thread should complete");
        assert!(text.is_none());
    }

    #[test]
    fn get_optional_text_returns_body_for_success() {
        let (url, handle) = run_http_server_once("200 OK", "aaaa  unity-cli-osx-arm64\n");
        let text = get_optional_text(&url).expect("200 should succeed");
        handle.join().expect("server thread should complete");
        assert_eq!(text.as_deref(), Some("aaaa  unity-cli-osx-arm64\n"));
    }

    #[test]
    fn get_json_retries_transient_server_error() {
        let (url, request_count, handle) = run_http_server_sequence(&[
            (
                "500 Internal Server Error",
                "{\"message\":\"server error\"}",
            ),
            ("200 OK", "{\"tag_name\":\"v1.2.3\"}"),
        ]);

        let release: ReleaseInfo =
            get_json(&url).expect("transient HTTP 500 should be retried successfully");

        handle.join().expect("server thread should complete");
        assert_eq!(release.tag_name, "v1.2.3");
        assert_eq!(
            *request_count
                .lock()
                .expect("request count lock should succeed"),
            2
        );
    }
}
