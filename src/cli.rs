use std::path::PathBuf;

use clap::{ArgAction, Args, Parser, Subcommand, ValueEnum};

#[cfg(test)]
mod test_command_tests {
    use super::*;

    #[test]
    fn package_commands_accept_local_and_cached_imports() {
        for args in [
            vec!["package", "import", "C:/packages/small.unitypackage"],
            vec!["package", "cache-list", "--cache-path", "C:/cache"],
            vec![
                "package",
                "cache-import",
                "Small",
                "--cache-path",
                "C:/cache",
            ],
            vec!["package", "import-status", "request-123"],
            vec!["package", "asset-store-open"],
            vec!["package", "asset-store-open", "12345"],
            vec![
                "package",
                "asset-store-wait",
                "Small",
                "--download-timeout-ms",
                "1000",
            ],
            vec![
                "package",
                "asset-store-import",
                "12345",
                "--cache-path",
                "C:/cache",
            ],
        ] {
            assert!(Cli::try_parse_from(std::iter::once("unity-cli").chain(args)).is_ok());
        }
    }

    #[test]
    fn asset_store_download_timeout_is_bounded() {
        for timeout in ["0", "-1", "86400001", "invalid"] {
            assert!(Cli::try_parse_from([
                "unity-cli",
                "package",
                "asset-store-wait",
                "Small",
                "--download-timeout-ms",
                timeout
            ])
            .is_err());
        }
    }

    #[test]
    fn test_command_accepts_report_output_without_changing_global_output() {
        use clap::{CommandFactory, FromArgMatches};
        let matches = Cli::command()
            .mut_arg("output", |arg| arg.global(false))
            .try_get_matches_from([
                "unity-cli",
                "test",
                "--mode",
                "editmode",
                "--report",
                "junit",
                "--output",
                "r.xml",
            ]);
        assert!(matches.is_ok(), "{matches:?}");
        assert!(Cli::from_arg_matches(&matches.unwrap()).is_ok());
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum TargetKind {
    Editor,
    Player,
    Device,
}

impl TargetKind {
    pub fn endpoint_kind(&self) -> crate::core::endpoint::EndpointKind {
        match self {
            Self::Editor => crate::core::endpoint::EndpointKind::Editor,
            Self::Player => crate::core::endpoint::EndpointKind::Player,
            Self::Device => crate::core::endpoint::EndpointKind::Device,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum, Default)]
pub enum OutputFormat {
    #[default]
    Text,
    Json,
}

#[derive(Debug, Parser)]
#[command(
    name = "unity-cli",
    version = crate::core::bridge::cli_version(),
    about = "Rust CLI for Unity Editor automation over Unity TCP protocol",
    arg_required_else_help = true
)]
pub struct Cli {
    #[arg(long, global = true, value_enum, default_value_t = OutputFormat::Text)]
    pub output: OutputFormat,

    #[arg(long, global = true)]
    pub host: Option<String>,

    #[arg(long, global = true)]
    pub port: Option<u16>,

    /// Target an Editor (default), local Player, or USB device (UNITY_CLI_TARGET).
    // clap's `env` feature is not enabled in this crate, so UNITY_CLI_TARGET
    // is honoured by EndpointKind::from_env during endpoint resolution.
    #[arg(long, global = true, value_enum)]
    pub target: Option<TargetKind>,

    /// Select an Android USB serial or iOS UDID. Implies --target device (UNITY_CLI_DEVICE).
    #[arg(long, global = true, value_name = "SERIAL", value_parser = clap::builder::NonEmptyStringValueParser::new())]
    pub device: Option<String>,

    /// Android package to select for this command only (requires --device-port).
    #[arg(long, global = true, requires = "device_port", value_parser = clap::builder::NonEmptyStringValueParser::new())]
    pub device_package: Option<String>,

    /// Android Player's listening port, not the local adb port.
    #[arg(long, global = true, requires = "device_package", value_parser = clap::value_parser!(u16).range(6400..=6420))]
    pub device_port: Option<u16>,

    // Discovery and execution may open separate connections within one command.
    #[arg(skip)]
    pub device_selection: std::sync::OnceLock<crate::core::device_transport::Selection>,

    /// Target the Unity Editor that has this project open (default: the
    /// project containing the current directory). Also read from UNITY_PROJECT_ROOT.
    #[arg(long, global = true, value_name = "PATH")]
    pub project_path: Option<PathBuf>,

    #[arg(long, global = true, value_name = "MS")]
    pub timeout_ms: Option<u64>,

    #[arg(short, long, global = true, action = ArgAction::Count)]
    pub verbose: u8,

    #[arg(long, global = true)]
    pub dry_run: bool,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Expose the existing CLI tools over MCP stdio, or configure a client.
    Mcp {
        #[command(subcommand)]
        command: Option<McpCommand>,
    },
    /// Run tests in an existing Editor or an automatically started headless Editor.
    Test(TestArgs),
    Raw(RawArgs),
    Editor {
        #[command(subcommand)]
        command: EditorCommand,
    },
    Tool {
        #[command(subcommand)]
        command: ToolCommand,
    },
    System {
        #[command(subcommand)]
        command: SystemCommand,
    },
    Scene {
        #[command(subcommand)]
        command: SceneCommand,
    },
    /// Import local .unitypackage files or downloaded Asset Store packages.
    Package {
        #[command(subcommand)]
        command: PackageCommand,
    },
    /// List USB phones and last observations, or forget a device.
    Devices {
        #[command(subcommand)]
        command: Option<DevicesCommand>,
    },
    Instances {
        #[command(subcommand)]
        command: InstancesCommand,
    },
    Lsp {
        #[command(subcommand)]
        command: LspCommand,
    },
    Cli {
        #[command(subcommand)]
        command: CliCommand,
    },
    Lspd {
        #[command(subcommand)]
        command: LspdCommand,
    },
    Unityd {
        #[command(subcommand)]
        command: UnitydCommand,
    },
    Skills {
        #[command(subcommand)]
        command: SkillsCommand,
    },
    Reference {
        #[command(subcommand)]
        command: ReferenceCommand,
    },
    /// Install the bridge into a Unity project and confirm the Editor connection.
    Setup {
        /// Unity project root (default: nearest ancestor with Packages/manifest.json).
        #[arg(long, value_name = "PATH")]
        project_path: Option<PathBuf>,
        /// Launch the project's Unity Editor (Unity Hub install path) when it is not reachable.
        #[arg(long, default_value_t = false)]
        launch_editor: bool,
        /// Seconds to wait for the Editor bridge (default: 0, or 900 with --launch-editor).
        #[arg(long, value_name = "SECS")]
        wait_secs: Option<u64>,
        /// Print the setup report (or dry-run steps) as JSON; same as --output json.
        #[arg(long)]
        json: bool,
    },
    /// Manage the com.akiojin.unity-cli-bridge package in a Unity project.
    Bridge {
        #[command(subcommand)]
        command: BridgeCommand,
    },
    /// Diagnose why the Unity bridge is unreachable (Safe Mode, missing bridge, port conflict, ...).
    Doctor(DoctorArgs),
    Batch {
        #[arg(long, value_name = "JSON")]
        json: Option<String>,
        #[arg(long)]
        stdin: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum PackageCommand {
    /// Import a .unitypackage without a dialog and wait for compilation/reload.
    Import { path: PathBuf },
    /// List downloaded .unitypackage files on the Editor's machine.
    CacheList {
        #[arg(long)]
        cache_path: Option<PathBuf>,
    },
    /// Import one cached package by exact name or the ID returned by cache-list.
    CacheImport {
        name_or_id: String,
        #[arg(long)]
        cache_path: Option<PathBuf>,
    },
    /// Read an import's saved state without restarting it.
    ImportStatus { request_id: String },
    /// Open My Assets and request a selection. Download remains manual.
    AssetStoreOpen {
        name_or_id: Option<String>,
        #[arg(long)]
        cache_path: Option<PathBuf>,
    },
    /// Wait for a complete downloaded package without opening or importing it.
    AssetStoreWait(AssetStoreDownloadArgs),
    /// Open My Assets, wait for manual Download, then import automatically.
    AssetStoreImport(AssetStoreDownloadArgs),
}

#[derive(Debug, Args)]
pub struct AssetStoreDownloadArgs {
    /// Exact Asset Store product ID or cached title/filename (without extension).
    pub name_or_id: String,
    #[arg(long)]
    pub cache_path: Option<PathBuf>,
    /// Maximum manual-download wait, separate from --timeout-ms for import.
    #[arg(long, default_value_t = 600_000, value_parser = clap::value_parser!(u64).range(1..=86_400_000))]
    pub download_timeout_ms: u64,
}

#[derive(Debug, Subcommand)]
pub enum McpCommand {
    /// Merge the unity-cli server into a client configuration atomically.
    Configure {
        #[arg(value_enum)]
        client: McpClient,
        /// Write project-scoped configuration (unsupported by Windsurf).
        #[arg(long)]
        local: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum McpClient {
    ClaudeCode,
    Cursor,
    Vscode,
    Windsurf,
    Codex,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum TestMode {
    Editmode,
    Playmode,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum TestReport {
    Junit,
    Nunit,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum TestOutputFormat {
    Text,
    Github,
}

#[derive(Debug, Args)]
pub struct TestArgs {
    #[arg(long, value_enum, default_value = "editmode")]
    pub mode: TestMode,
    #[arg(long)]
    pub filter: Option<String>,
    #[arg(long, value_enum, default_value = "junit")]
    pub report: TestReport,
    #[arg(
        long = "output",
        id = "output",
        value_name = "FILE",
        default_value = "test-results.xml"
    )]
    pub report_output: PathBuf,
    #[arg(long, default_value_t = 600, value_parser = clap::value_parser!(u64).range(1..))]
    pub timeout: u64,
    #[arg(long, value_enum, default_value = "text")]
    pub output_format: TestOutputFormat,
    /// Run PlayMode tests with Domain Reload disabled.
    #[arg(long)]
    pub disable_domain_reload: bool,
}

#[derive(Debug, Args)]
pub struct DoctorArgs {
    /// Unity project root. Defaults to UNITY_PROJECT_ROOT or the nearest Unity project above the current directory.
    #[arg(long, value_name = "DIR")]
    pub project_path: Option<PathBuf>,
}

#[derive(Debug, Subcommand)]
pub enum ToolCommand {
    List(ToolListArgs),
    Schema {
        tool_name: Option<String>,
    },
    Call(RawArgs),
    #[command(external_subcommand)]
    External(Vec<String>),
}

#[derive(Debug, Args, Default)]
pub struct ToolListArgs {
    /// Case-insensitive substring matched against tool names and one-line descriptions.
    #[arg(long, value_name = "TEXT")]
    pub query: Option<String>,

    /// Tool category name or slug (e.g. `scenes`, `playback-testing`).
    #[arg(long, value_name = "NAME")]
    pub category: Option<String>,

    /// Emit only `{name, description}` entries instead of full tool descriptors.
    #[arg(long, conflicts_with = "names_only")]
    pub compact: bool,

    /// Emit only tool names (the JSON list format used before dynamic discovery).
    #[arg(long)]
    pub names_only: bool,

    /// Maximum number of tools to return after filtering.
    #[arg(long, value_name = "N")]
    pub limit: Option<usize>,

    /// Number of filtered tools to skip before `--limit` applies.
    #[arg(long, value_name = "N", default_value_t = 0)]
    pub offset: usize,
}

#[derive(Debug, Args)]
pub struct RawArgs {
    pub tool_name: String,

    #[arg(long, value_name = "JSON")]
    pub json: Option<String>,

    #[arg(long, value_name = "FILE")]
    pub params_file: Option<PathBuf>,
}

#[derive(Debug, Subcommand)]
pub enum SystemCommand {
    Ping {
        #[arg(long)]
        message: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum, Default)]
pub enum EvalMode {
    #[default]
    Expression,
    Statements,
}

#[derive(Debug, Subcommand)]
pub enum EditorCommand {
    /// Launch the project's installed Unity Editor (installation is delegated to `unity install`).
    Open {
        /// Keep a batch-mode Editor running without a GUI.
        #[arg(long)]
        headless: bool,
        /// Wait for this project's Bridge to answer, up to this many seconds.
        #[arg(long, value_name = "SEC", default_value_t = 0)]
        wait_ready: u64,
    },
    /// Quit the target Editor; refuses unsaved scenes unless --force is supplied.
    Close {
        #[arg(long)]
        force: bool,
    },
    /// Report whether the project's Editor is stopped, starting, compiling, in Safe Mode or ready.
    Status,
    /// Evaluate synchronous C# in the Editor. Timeout does not cancel execution.
    Eval {
        code: String,
        #[arg(long, value_enum, default_value_t = EvalMode::Expression)]
        mode: EvalMode,
        /// Reuse this ID to query the result after a timeout. Never retry with a new ID.
        #[arg(long)]
        request_id: Option<String>,
    },
    /// Retrieve a result from the current Editor domain (unknown after reload).
    EvalStatus { request_id: String },
    /// Show eval counters of the current Editor domain: loaded assemblies, caches and memory.
    EvalStats {
        /// Run a managed garbage collection before reading memory.
        #[arg(long)]
        collect: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum SceneCommand {
    Create {
        scene_name: String,

        #[arg(long)]
        path: Option<String>,

        #[arg(long, default_value_t = true)]
        load_scene: bool,

        #[arg(long, default_value_t = false)]
        add_to_build_settings: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum DevicesCommand {
    /// Remove only the local observation. Retain build credentials.
    Forget { serial: String },
}

#[derive(Debug, Subcommand)]
pub enum InstancesCommand {
    List {
        #[arg(long, value_name = "CSV")]
        ports: Option<String>,

        #[arg(long, default_value = crate::config::DEFAULT_HOST)]
        host: String,

        #[arg(long, value_name = "MS", default_value_t = 1000)]
        timeout_ms: u64,
    },
    SetActive {
        id: String,

        #[arg(long, value_name = "MS", default_value_t = 1000)]
        timeout_ms: u64,
    },
}

#[derive(Debug, Subcommand)]
pub enum BridgeCommand {
    /// Add the OpenUPM registry and the bridge (CLI version) to Packages/manifest.json. Idempotent.
    Install {
        #[arg(long, value_name = "PATH")]
        project_path: Option<PathBuf>,
    },
    /// Pin the bridge dependency to the CLI version.
    Upgrade {
        #[arg(long, value_name = "PATH")]
        project_path: Option<PathBuf>,
    },
    /// Show the declared / resolved bridge version and the CLI version check.
    Status {
        #[arg(long, value_name = "PATH")]
        project_path: Option<PathBuf>,
    },
}

#[derive(Debug, Subcommand)]
pub enum LspCommand {
    Install,
    Doctor,
}

#[derive(Debug, Subcommand)]
pub enum CliCommand {
    Install {
        #[arg(long, default_value_t = false)]
        force: bool,
    },
    Doctor,
}

#[derive(Debug, Subcommand)]
pub enum LspdCommand {
    Start,
    Stop,
    Status,
    #[command(hide = true)]
    Serve,
}

#[derive(Debug, Subcommand)]
pub enum UnitydCommand {
    Start,
    Stop,
    Status,
    #[command(hide = true)]
    Serve,
}

#[derive(Debug, Clone, Copy, ValueEnum, Default)]
pub enum SkillSeverity {
    #[default]
    Warning,
    Error,
}

#[derive(Debug, Clone, Copy, ValueEnum, Default)]
pub enum SkillFormat {
    #[default]
    Text,
    Json,
}

#[derive(Debug, Subcommand)]
pub enum SkillsCommand {
    /// Install bundled skills for an AI client (global by default).
    Install {
        #[arg(value_enum)]
        client: crate::skills::distribution::SkillClient,
        /// Install in the current directory instead of the user's home.
        #[arg(long)]
        local: bool,
        /// Replace conflicting files; symlinks are always refused.
        #[arg(long)]
        force: bool,
    },
    /// Sync installed skills to this binary's bundled version.
    Refresh {
        /// Omit to refresh all installed clients in the selected scope.
        #[arg(value_enum)]
        client: Option<crate::skills::distribution::SkillClient>,
        #[arg(long)]
        local: bool,
        #[arg(long)]
        force: bool,
    },
    /// List embedded skills, or print one skill's SKILL.md.
    Show { name: Option<String> },
    /// Validate Claude Code / Codex skill directories against Skill Contract v1.
    Lint {
        /// Skills root (default: auto-detect `.claude-plugin/plugins/unity-cli/skills`).
        #[arg(long, value_name = "PATH")]
        root: Option<PathBuf>,

        /// Output format.
        #[arg(long, value_enum, default_value_t = SkillFormat::Text)]
        format: SkillFormat,

        /// Severity gate; `error` exits non-zero on any violation.
        #[arg(long, value_enum, default_value_t = SkillSeverity::Warning)]
        severity: SkillSeverity,
    },
}

#[derive(Debug, Subcommand)]
pub enum ReferenceCommand {
    /// Fetch UnityCsReference for the active Unity version into the local cache.
    Fetch {
        #[arg(long)]
        version: Option<String>,
        #[arg(long)]
        branch: Option<String>,
        #[arg(long, default_value_t = false)]
        force: bool,
        #[arg(long, default_value_t = false)]
        accept_license: bool,
    },
    /// Show cached UnityCsReference versions and disk usage.
    Status {
        #[arg(long)]
        version: Option<String>,
    },
    /// Search the cached reference source for a pattern (file-level hits).
    Search {
        pattern: String,
        #[arg(long)]
        version: Option<String>,
        #[arg(long)]
        path: Option<String>,
        #[arg(long)]
        max_results: Option<u64>,
        #[arg(long, default_value_t = false)]
        regex: bool,
    },
    /// Grep the cached reference source line-by-line with optional context.
    Grep {
        pattern: String,
        #[arg(long)]
        version: Option<String>,
        #[arg(long)]
        file_glob: Option<String>,
        #[arg(long, default_value_t = 0)]
        context: u32,
    },
    /// View a file from the cached reference source with an optional line range.
    View {
        path: String,
        #[arg(long)]
        version: Option<String>,
        #[arg(long)]
        start_line: Option<u32>,
        #[arg(long)]
        max_lines: Option<u32>,
    },
    /// Find a symbol (class/interface/struct/enum) in the cached reference index.
    FindSymbol {
        #[arg(long)]
        name: String,
        #[arg(long)]
        kind: Option<String>,
        #[arg(long)]
        namespace: Option<String>,
        #[arg(long)]
        version: Option<String>,
    },
    /// Diff a symbol or path range between two cached Unity versions.
    Diff {
        #[arg(long)]
        from: String,
        #[arg(long)]
        to: String,
        #[arg(long)]
        symbol: Option<String>,
        #[arg(long)]
        path: Option<String>,
        #[arg(long)]
        max_symbols: Option<u64>,
    },
    /// Resolve the C# token at a cursor position to candidate reference cache entries.
    ResolveSymbolAt {
        path: String,
        #[arg(long)]
        line: u32,
        #[arg(long)]
        column: u32,
        #[arg(long)]
        version: Option<String>,
    },
    /// Build the embedding index for a cached Unity version (uses fastembed).
    EmbedBuild {
        #[arg(long)]
        version: Option<String>,
    },
    /// Semantic search over the embedding index for a cached Unity version.
    EmbedSearch {
        #[arg(long)]
        query: String,
        #[arg(long)]
        version: Option<String>,
        #[arg(long)]
        top_k: Option<u64>,
    },
    /// Remove old UnityCsReference snapshots, keeping the newest entries.
    Clean {
        #[arg(long, default_value_t = 1)]
        keep: u64,
        #[arg(long)]
        version: Option<String>,
        #[arg(long, default_value_t = false)]
        dry_run: bool,
    },
}
