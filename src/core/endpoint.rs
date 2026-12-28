use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::core::config::{default_host, default_port};
use crate::core::editor_discovery::{self, DiscoveredEditor, TargetError};
use crate::core::instances;
use crate::core::player_discovery::{self, DiscoveredPlayer, PlayerTargetError};

/// Discovery route. Both local and USB Players use the Player catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EndpointKind {
    #[default]
    Editor,
    Player,
    Device,
}

impl EndpointKind {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "editor" => Some(Self::Editor),
            "player" => Some(Self::Player),
            "device" => Some(Self::Device),
            _ => None,
        }
    }

    pub fn from_env() -> Option<Self> {
        crate::core::config::read_env(&["UNITY_CLI_TARGET"])
            .and_then(|raw| Self::parse(&raw))
            .or_else(|| crate::core::config::read_env(&["UNITY_CLI_DEVICE"]).map(|_| Self::Device))
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Editor => "editor",
            Self::Player => "player",
            Self::Device => "device",
        }
    }
}

/// Why an endpoint was selected. Logged at `-v` to diagnose routing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionRule {
    PortFlag,
    PortEnv,
    HostFlag,
    /// `doctor` reads the port from the project's Bridge settings.
    ProjectSettings,
    /// A path from the caller: `--project-path`, or the project that `setup`,
    /// `doctor`, `editor` and `test` work on.
    ProjectPath,
    ProjectRootEnv,
    ActiveInstance,
    CurrentDir,
    OnlyRunning,
    Default,
}

impl SelectionRule {
    fn as_str(self) -> &'static str {
        match self {
            Self::PortFlag => "--port",
            Self::PortEnv => "UNITY_CLI_PORT",
            Self::HostFlag => "--host",
            Self::ProjectSettings => "project settings",
            Self::ProjectPath => "project path",
            Self::ProjectRootEnv => "UNITY_PROJECT_ROOT",
            Self::ActiveInstance => "instances set-active",
            Self::CurrentDir => "current directory",
            Self::OnlyRunning => "only running instance",
            Self::Default => "default endpoint",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedEndpoint {
    pub host: String,
    pub port: u16,
    pub kind: EndpointKind,
    pub rule: SelectionRule,
    /// Project path and pid, when the rule selected a lockfile.
    pub process: Option<(String, u32)>,
}

impl ResolvedEndpoint {
    fn new(host: String, port: u16, kind: EndpointKind, rule: SelectionRule) -> Self {
        Self {
            host,
            port,
            kind,
            rule,
            process: None,
        }
    }

    /// Diagnostic text for `-v`. It uses only what the selection already
    /// loaded, and never the auth token.
    fn describe(&self) -> String {
        let mut text = format!(
            "{} endpoint {}:{} via {}",
            self.kind.as_str(),
            self.host,
            self.port,
            self.rule.as_str()
        );
        if let Some((project, pid)) = &self.process {
            text.push_str(&format!(" (project={project}, pid={pid})"));
        }
        text
    }

    fn logged(self) -> Self {
        tracing::debug!("{}", self.describe());
        self
    }
}

/// Resolves the Unity endpoint for a command. Precedence:
/// 1. explicit port (`--port` / `UNITY_CLI_PORT`), then `--host` alone
///    (`UNITY_CLI_HOST` alone only sets the host of the default in step 6)
/// 2. project path (`--project-path` / `UNITY_PROJECT_ROOT`) via lockfiles
/// 3. the `instances set-active` selection
/// 4. the deepest running project containing the current directory
/// 5. the only running Editor; several running Editors are `AMBIGUOUS_EDITOR`
/// 6. the default endpoint (Bridge versions without lockfiles)
pub fn resolve_endpoint(
    host_override: Option<String>,
    port_override: Option<u16>,
    project_path_override: Option<PathBuf>,
) -> Result<ResolvedEndpoint> {
    resolve_endpoint_targeted(
        host_override,
        port_override,
        project_path_override,
        EndpointKind::from_env().unwrap_or_default(),
    )
}

/// Like [`resolve_endpoint`], but for an explicitly requested target kind.
/// An explicit `--target` (carried in `target`) wins over `UNITY_CLI_TARGET`.
pub fn resolve_endpoint_targeted(
    host_override: Option<String>,
    port_override: Option<u16>,
    project_path_override: Option<PathBuf>,
    target: EndpointKind,
) -> Result<ResolvedEndpoint> {
    select_endpoint(host_override, port_override, project_path_override, target)
        .map(ResolvedEndpoint::logged)
}

fn select_endpoint(
    host_override: Option<String>,
    port_override: Option<u16>,
    project_path_override: Option<PathBuf>,
    target: EndpointKind,
) -> Result<ResolvedEndpoint> {
    // Explicit endpoints never read lockfiles or the working directory.
    if let Some(endpoint) = explicit_endpoint(host_override.clone(), port_override) {
        return Ok(ResolvedEndpoint {
            kind: target,
            ..endpoint
        });
    }
    if target == EndpointKind::Device {
        anyhow::bail!("DEVICE_NOT_FOUND: no USB device endpoint resolved");
    }
    if target == EndpointKind::Player {
        let players = player_discovery::discover_players();
        let cwd = std::env::current_dir().ok();
        return resolve_player_endpoint_with(project_path_override, &players, cwd.as_deref());
    }
    let editors = editor_discovery::discover();
    let cwd = std::env::current_dir().ok();
    resolve_endpoint_with(
        host_override,
        port_override,
        project_path_override,
        &editors,
        cwd.as_deref(),
    )
}

fn resolve_player_endpoint_with(
    project_path_override: Option<PathBuf>,
    players: &[DiscoveredPlayer],
    cwd: Option<&Path>,
) -> Result<ResolvedEndpoint> {
    let live: Vec<DiscoveredPlayer> = players.iter().filter(|p| p.is_live()).cloned().collect();
    let project_path = project_path_override
        .map(|path| (path, SelectionRule::ProjectPath))
        .or_else(|| {
            crate::core::config::read_env(&["UNITY_PROJECT_ROOT"])
                .map(|root| (PathBuf::from(root), SelectionRule::ProjectRootEnv))
        });
    if let Some((project_path, rule)) = project_path {
        let matches = player_discovery::select_players_for_path(players, &project_path);
        return match matches.as_slice() {
            [player] => Ok(endpoint_of_player(player, rule)),
            [] => Err(PlayerTargetError::NotFound {
                message: format!(
                    "No running Unity Player found for project path {}. Start a Development Build with UNITY_CLI_RUNTIME defined.",
                    project_path.display()
                ),
                candidates: live,
            }
            .into()),
            many => Err(ambiguous_player(&project_path.display().to_string(), many)),
        };
    }
    if let Some(cwd) = cwd {
        let matches = player_discovery::select_players_for_path(players, cwd);
        match matches.as_slice() {
            [player] => return Ok(endpoint_of_player(player, SelectionRule::CurrentDir)),
            [] => {}
            many => return Err(ambiguous_player(&cwd.display().to_string(), many)),
        }
    }
    match live.as_slice() {
        [player] => Ok(endpoint_of_player(player, SelectionRule::OnlyRunning)),
        [] => Err(PlayerTargetError::NotFound {
            message: "No running Unity Player found. Start a Development Build with UNITY_CLI_RUNTIME defined, or pass --port.".into(),
            candidates: live,
        }
        .into()),
        _ => Err(PlayerTargetError::Ambiguous {
            message: format!(
                "{} Unity Players are running. Pass --project-path <path> (or run inside a project) to choose one.",
                live.len()
            ),
            candidates: live,
        }
        .into()),
    }
}

fn endpoint_of_player(player: &DiscoveredPlayer, rule: SelectionRule) -> ResolvedEndpoint {
    ResolvedEndpoint {
        process: Some((player.lock.project_path.clone(), player.lock.pid)),
        ..ResolvedEndpoint::new(
            player.lock.host.clone(),
            player.lock.port,
            EndpointKind::Player,
            rule,
        )
    }
}

fn ambiguous_player(target: &str, matches: &[&DiscoveredPlayer]) -> anyhow::Error {
    PlayerTargetError::Ambiguous {
        message: format!(
            "{} running Unity Players match {target}. Pass --port to choose one.",
            matches.len()
        ),
        candidates: matches.iter().map(|player| (*player).clone()).collect(),
    }
    .into()
}

/// Resolves the Editor for one known project (`setup`, `doctor`). When no
/// Editor has that project open yet, the default endpoint is used instead of
/// `EDITOR_NOT_FOUND`: those commands launch or diagnose that Editor.
pub fn resolve_endpoint_for_project(
    host_override: Option<String>,
    port_override: Option<u16>,
    project_path: &Path,
) -> Result<ResolvedEndpoint> {
    if let Some(endpoint) = explicit_endpoint(host_override.clone(), port_override) {
        return Ok(endpoint.logged());
    }
    resolve_endpoint_for_project_with(
        host_override,
        port_override,
        project_path,
        &editor_discovery::discover(),
    )
    .map(ResolvedEndpoint::logged)
}

/// Resolves the Editor for `doctor` on the port in the project's Bridge settings.
pub fn resolve_endpoint_for_settings_port(
    host_override: Option<String>,
    port: u16,
) -> ResolvedEndpoint {
    ResolvedEndpoint::new(
        explicit_host(host_override),
        port,
        EndpointKind::Editor,
        SelectionRule::ProjectSettings,
    )
    .logged()
}

fn explicit_host(host_override: Option<String>) -> String {
    host_override.map_or_else(default_host, |value| value.trim().to_string())
}

fn resolve_endpoint_for_project_with(
    host_override: Option<String>,
    port_override: Option<u16>,
    project_path: &Path,
    editors: &[DiscoveredEditor],
) -> Result<ResolvedEndpoint> {
    match resolve_endpoint_with(
        host_override,
        port_override,
        Some(project_path.to_path_buf()),
        editors,
        None,
    ) {
        Err(error) if matches!(error.downcast_ref(), Some(TargetError::NotFound { .. })) => {
            Ok(default_endpoint())
        }
        result => result,
    }
}

fn resolve_endpoint_with(
    host_override: Option<String>,
    port_override: Option<u16>,
    project_path_override: Option<PathBuf>,
    editors: &[DiscoveredEditor],
    cwd: Option<&Path>,
) -> Result<ResolvedEndpoint> {
    if let Some(endpoint) = explicit_endpoint(host_override, port_override) {
        return Ok(endpoint);
    }

    let live: Vec<DiscoveredEditor> = editors.iter().filter(|e| e.is_live()).cloned().collect();

    let from_flag = project_path_override.is_some();
    let project_path = project_path_override
        .map(|path| (path, SelectionRule::ProjectPath))
        .or_else(|| {
            crate::core::config::read_env(&["UNITY_PROJECT_ROOT"])
                .map(|root| (PathBuf::from(root), SelectionRule::ProjectRootEnv))
        });
    if let Some((project_path, rule)) = project_path {
        let matches = editor_discovery::select_for_path(editors, &project_path);
        match matches.as_slice() {
            [editor] => return Ok(endpoint_of(editor, rule)),
            [] if !from_flag && live.is_empty() => {}
            [] => {
                return Err(TargetError::NotFound {
                    message: format!(
                        "No running Unity Editor found for project path {}. Run `unity-cli instances list` to see running Editors.",
                        project_path.display()
                    ),
                    candidates: live,
                }
                .into())
            }
            many => return Err(ambiguous(&project_path.display().to_string(), many)),
        }
    }

    if let Some((active_host, active_port)) = instances::active_endpoint()? {
        return Ok(ResolvedEndpoint::new(
            active_host,
            active_port,
            EndpointKind::Editor,
            SelectionRule::ActiveInstance,
        ));
    }

    if let Some(cwd) = cwd {
        let matches = editor_discovery::select_for_path(editors, cwd);
        match matches.as_slice() {
            [editor] => return Ok(endpoint_of(editor, SelectionRule::CurrentDir)),
            [] => {}
            many => return Err(ambiguous(&cwd.display().to_string(), many)),
        }
    }

    match live.as_slice() {
        [editor] => Ok(endpoint_of(editor, SelectionRule::OnlyRunning)),
        [] => Ok(default_endpoint()),
        _ => Err(TargetError::Ambiguous {
            message: format!(
                "{} Unity Editors are running and none contains the current directory. Pass --project-path <path> (or run inside a project) to choose one.",
                live.len()
            ),
            candidates: live,
        }
        .into()),
    }
}

/// `--port` / `UNITY_CLI_PORT` (with `--host` or `UNITY_CLI_HOST`), or `--host`
/// alone on the default port.
///
/// `UNITY_CLI_HOST` on its own is not an explicit endpoint: it only replaces
/// the host of the default endpoint. A host set once in the environment (for
/// example the documented default `127.0.0.1`, or `::1`) must not pin every
/// command to port 6400 and silently bypass `--project-path`, the cwd and
/// `instances set-active`.
pub(crate) fn explicit_endpoint(
    host_override: Option<String>,
    port_override: Option<u16>,
) -> Option<ResolvedEndpoint> {
    let (port, rule) = if let Some(port) = port_override {
        (port, SelectionRule::PortFlag)
    } else if let Some(port) = crate::core::config::read_env_u16("UNITY_CLI_PORT") {
        (port, SelectionRule::PortEnv)
    } else if host_override.is_some() {
        (default_port(), SelectionRule::HostFlag)
    } else {
        return None;
    };
    // explicit_host() reads UNITY_CLI_HOST, so it still pairs with a port.
    Some(ResolvedEndpoint::new(
        explicit_host(host_override),
        port,
        EndpointKind::Editor,
        rule,
    ))
}

fn endpoint_of(editor: &DiscoveredEditor, rule: SelectionRule) -> ResolvedEndpoint {
    ResolvedEndpoint {
        process: Some((editor.lock.project_path.clone(), editor.lock.pid)),
        ..ResolvedEndpoint::new(
            editor.lock.host.clone(),
            editor.lock.port,
            EndpointKind::Editor,
            rule,
        )
    }
}

fn default_endpoint() -> ResolvedEndpoint {
    ResolvedEndpoint::new(
        default_host(),
        default_port(),
        EndpointKind::Editor,
        SelectionRule::Default,
    )
}

fn ambiguous(target: &str, matches: &[&DiscoveredEditor]) -> anyhow::Error {
    TargetError::Ambiguous {
        message: format!(
            "{} running Unity Editors match {target}. Pass --port to choose one.",
            matches.len()
        ),
        candidates: matches.iter().map(|editor| (*editor).clone()).collect(),
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::{
        resolve_endpoint, resolve_endpoint_for_project_with, resolve_endpoint_with, SelectionRule,
    };
    use crate::core::editor_discovery::tests::{dead_pid, live_pid, write_lock};
    use crate::core::editor_discovery::{discover, DiscoveredEditor, TargetError};
    use std::path::{Path, PathBuf};

    struct Isolated {
        _guard: std::sync::MutexGuard<'static, ()>,
        dir: tempfile::TempDir,
    }

    impl Isolated {
        fn new() -> Self {
            let guard = crate::test_env::env_lock()
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let dir = tempfile::tempdir().unwrap();
            for key in ["UNITY_CLI_HOST", "UNITY_CLI_PORT", "UNITY_PROJECT_ROOT"] {
                std::env::remove_var(key);
            }
            std::env::set_var("UNITY_CLI_EDITORS_DIR", dir.path().join("editors"));
            std::env::set_var("UNITY_CLI_REGISTRY_PATH", dir.path().join("instances.json"));
            Self { _guard: guard, dir }
        }

        fn project(&self, name: &str) -> PathBuf {
            let path = self.dir.path().join(name);
            std::fs::create_dir_all(path.join("Assets")).unwrap();
            path
        }

        fn lock(&self, project: &Path, port: u16) {
            write_lock(
                &self.dir.path().join("editors"),
                live_pid(),
                project,
                port,
                now(),
            );
        }

        fn editors(&self) -> Vec<DiscoveredEditor> {
            discover()
        }
    }

    impl Drop for Isolated {
        fn drop(&mut self) {
            for key in [
                "UNITY_CLI_EDITORS_DIR",
                "UNITY_CLI_REGISTRY_PATH",
                "UNITY_CLI_HOST",
                "UNITY_CLI_PORT",
                "UNITY_PROJECT_ROOT",
            ] {
                std::env::remove_var(key);
            }
        }
    }

    fn now() -> f64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs_f64()
    }

    fn target_error(error: anyhow::Error) -> TargetError {
        error
            .downcast::<TargetError>()
            .expect("error should be a TargetError")
    }

    #[test]
    fn cli_override_wins_over_active_instance() {
        let _env = Isolated::new();
        std::env::set_var("UNITY_CLI_HOST", "env-host");
        std::env::set_var("UNITY_CLI_PORT", "7777");
        let value = resolve_endpoint(Some("cli-host".to_string()), Some(9999), None)
            .expect("endpoint should resolve");
        assert_eq!(value.host, "cli-host");
        assert_eq!(value.port, 9999);
    }

    #[test]
    fn env_port_wins_when_no_cli_override() {
        let _env = Isolated::new();
        std::env::set_var("UNITY_CLI_HOST", "env-host");
        std::env::set_var("UNITY_CLI_PORT", "7777");
        let value = resolve_endpoint(None, None, None).expect("endpoint should resolve");
        assert_eq!(value.host, "env-host");
        assert_eq!(value.port, 7777);
    }

    #[test]
    fn host_env_alone_keeps_project_path_selection() {
        let env = Isolated::new();
        let (a, b) = (env.project("A"), env.project("B"));
        env.lock(&a, 6400);
        env.lock(&b, 6401);
        std::env::set_var("UNITY_CLI_HOST", "127.0.0.1");

        let value =
            resolve_endpoint_with(None, None, Some(b), &env.editors(), Some(env.dir.path()))
                .unwrap();

        assert_eq!(value.port, 6401);
    }

    #[test]
    fn host_env_alone_keeps_project_root_and_cwd_selection() {
        let env = Isolated::new();
        let (a, b) = (env.project("A"), env.project("B"));
        env.lock(&a, 6400);
        env.lock(&b, 6401);
        std::env::set_var("UNITY_CLI_HOST", "127.0.0.1");

        let from_cwd =
            resolve_endpoint_with(None, None, None, &env.editors(), Some(&b.join("Assets")))
                .unwrap();
        std::env::set_var("UNITY_PROJECT_ROOT", &b);
        let from_root =
            resolve_endpoint_with(None, None, None, &env.editors(), Some(env.dir.path())).unwrap();

        assert_eq!(from_cwd.port, 6401);
        assert_eq!(from_root.port, 6401);
    }

    #[test]
    fn host_env_alone_is_the_host_of_the_default_endpoint() {
        let env = Isolated::new();
        std::env::set_var("UNITY_CLI_HOST", "::1");

        let value = resolve_endpoint_with(None, None, None, &[], Some(env.dir.path())).unwrap();

        assert_eq!((value.host.as_str(), value.port), ("::1", 6400));
    }

    #[test]
    fn host_flag_alone_still_selects_the_default_port() {
        let env = Isolated::new();
        let (a, b) = (env.project("A"), env.project("B"));
        env.lock(&a, 6400);
        env.lock(&b, 6401);

        let value = resolve_endpoint_with(
            Some("cli-host".to_string()),
            None,
            Some(b),
            &env.editors(),
            None,
        )
        .unwrap();

        assert_eq!((value.host.as_str(), value.port), ("cli-host", 6400));
    }

    #[test]
    fn host_env_alone_is_not_an_explicit_endpoint() {
        let _env = Isolated::new();
        // Not the default host, so a fallback to the hardcoded loopback address
        // fails the explicit-port assertion below.
        std::env::set_var("UNITY_CLI_HOST", "env.test");

        assert!(super::explicit_endpoint(None, None).is_none());
        let with_port = super::explicit_endpoint(None, Some(7000)).unwrap();
        assert_eq!(
            (with_port.host.as_str(), with_port.port),
            ("env.test", 7000)
        );
    }

    #[test]
    fn explicit_port_wins_over_project_path_and_lockfiles() {
        let env = Isolated::new();
        let a = env.project("A");
        env.lock(&a, 6401);
        let value =
            resolve_endpoint_with(None, Some(6555), Some(a.clone()), &env.editors(), Some(&a))
                .unwrap();
        assert_eq!(value.port, 6555);
    }

    #[test]
    fn project_path_selects_matching_editor() {
        let env = Isolated::new();
        let (a, b) = (env.project("A"), env.project("B"));
        env.lock(&a, 6400);
        env.lock(&b, 6401);
        let editors = env.editors();
        let outside = env.dir.path();

        let to_a =
            resolve_endpoint_with(None, None, Some(a.clone()), &editors, Some(outside)).unwrap();
        let to_b =
            resolve_endpoint_with(None, None, Some(b.join("Assets")), &editors, Some(outside))
                .unwrap();

        assert_eq!((to_a.host.as_str(), to_a.port), ("127.0.0.1", 6400));
        assert_eq!(to_b.port, 6401);
    }

    #[test]
    fn unity_project_root_env_acts_as_project_path() {
        let env = Isolated::new();
        let (a, b) = (env.project("A"), env.project("B"));
        env.lock(&a, 6400);
        env.lock(&b, 6401);
        std::env::set_var("UNITY_PROJECT_ROOT", &b);

        let value =
            resolve_endpoint_with(None, None, None, &env.editors(), Some(env.dir.path())).unwrap();

        assert_eq!(value.port, 6401);
    }

    #[test]
    fn project_command_targets_its_own_editor_among_several() {
        let env = Isolated::new();
        let (a, b) = (env.project("A"), env.project("B"));
        env.lock(&a, 6400);
        env.lock(&b, 6401);

        let value = resolve_endpoint_for_project_with(None, None, &b, &env.editors()).unwrap();

        assert_eq!(value.port, 6401);
    }

    #[test]
    fn project_command_without_its_editor_uses_default_endpoint() {
        let env = Isolated::new();
        let (a, b, c) = (env.project("A"), env.project("B"), env.project("C"));
        env.lock(&a, 6401);
        env.lock(&b, 6402);

        let value = resolve_endpoint_for_project_with(None, None, &c, &env.editors()).unwrap();

        assert_eq!(value.host, crate::core::config::default_host());
        assert_eq!(value.port, crate::core::config::default_port());
    }

    #[test]
    fn project_path_without_running_editor_is_not_found() {
        let env = Isolated::new();
        let (a, b) = (env.project("A"), env.project("B"));
        env.lock(&a, 6400);

        let error = resolve_endpoint_with(None, None, Some(b), &env.editors(), None).unwrap_err();

        let error = target_error(error);
        assert_eq!(error.code(), "EDITOR_NOT_FOUND");
    }

    #[test]
    fn project_root_env_falls_back_to_default_without_any_lockfile() {
        let env = Isolated::new();
        std::env::set_var("UNITY_PROJECT_ROOT", env.project("A"));

        let value = resolve_endpoint_with(None, None, None, &[], None).unwrap();

        assert_eq!((value.host.as_str(), value.port), ("127.0.0.1", 6400));
    }

    #[test]
    fn cwd_inside_project_selects_that_editor() {
        let env = Isolated::new();
        let (a, b) = (env.project("A"), env.project("B"));
        env.lock(&a, 6400);
        env.lock(&b, 6401);

        let value =
            resolve_endpoint_with(None, None, None, &env.editors(), Some(&b.join("Assets")))
                .unwrap();

        assert_eq!(value.port, 6401);
    }

    #[test]
    fn cwd_outside_projects_with_two_editors_is_ambiguous() {
        let env = Isolated::new();
        let (a, b) = (env.project("A"), env.project("B"));
        env.lock(&a, 6400);
        env.lock(&b, 6401);

        let error = resolve_endpoint_with(None, None, None, &env.editors(), Some(env.dir.path()))
            .unwrap_err();

        let error = target_error(error);
        assert_eq!(error.code(), "AMBIGUOUS_EDITOR");
        let json = error.to_json();
        assert_eq!(json["data"]["candidates"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn single_running_editor_is_used_from_anywhere() {
        let env = Isolated::new();
        let a = env.project("A");
        env.lock(&a, 6402);

        let value =
            resolve_endpoint_with(None, None, None, &env.editors(), Some(env.dir.path())).unwrap();

        assert_eq!(value.port, 6402);
    }

    #[test]
    fn stale_editors_do_not_cause_ambiguity() {
        let env = Isolated::new();
        let (a, b) = (env.project("A"), env.project("B"));
        env.lock(&a, 6400);
        write_lock(&env.dir.path().join("editors"), dead_pid(), &b, 6401, now());

        let value =
            resolve_endpoint_with(None, None, None, &env.editors(), Some(env.dir.path())).unwrap();

        assert_eq!(value.port, 6400);
    }

    #[test]
    fn active_instance_keeps_priority_over_lockfile_discovery() {
        let env = Isolated::new();
        let (a, b) = (env.project("A"), env.project("B"));
        env.lock(&a, 6400);
        env.lock(&b, 6401);
        std::fs::write(
            env.dir.path().join("instances.json"),
            r#"{"active_id":"127.0.0.1:6499","entries":[]}"#,
        )
        .unwrap();

        let value = resolve_endpoint_with(None, None, None, &env.editors(), Some(&a)).unwrap();

        assert_eq!(value.port, 6499);
    }

    #[test]
    fn explicit_endpoints_report_their_rule() {
        let _env = Isolated::new();
        let rule = |host: Option<&str>, port| {
            super::explicit_endpoint(host.map(str::to_string), port)
                .unwrap()
                .rule
        };

        assert_eq!(rule(None, Some(7000)), SelectionRule::PortFlag);
        assert_eq!(rule(Some("h"), Some(7000)), SelectionRule::PortFlag);
        assert_eq!(rule(Some("h"), None), SelectionRule::HostFlag);
        std::env::set_var("UNITY_CLI_PORT", "7777");
        assert_eq!(rule(None, None), SelectionRule::PortEnv);
        assert_eq!(rule(Some("h"), None), SelectionRule::PortEnv);
        assert_eq!(rule(None, Some(7000)), SelectionRule::PortFlag);

        let settings = super::resolve_endpoint_for_settings_port(Some(" h ".to_string()), 6410);
        assert_eq!(settings.rule, SelectionRule::ProjectSettings);
        assert_eq!((settings.host.as_str(), settings.port), ("h", 6410));
    }

    #[test]
    fn editor_selection_reports_its_rule() {
        let env = Isolated::new();
        let (a, b) = (env.project("A"), env.project("B"));
        env.lock(&a, 6400);
        let one = env.editors();
        env.lock(&b, 6401);
        let two = env.editors();
        let outside = env.dir.path();
        let rule = |path: Option<&PathBuf>, editors: &[DiscoveredEditor], cwd: &Path| {
            resolve_endpoint_with(None, None, path.cloned(), editors, Some(cwd))
                .unwrap()
                .rule
        };

        assert_eq!(rule(Some(&b), &two, outside), SelectionRule::ProjectPath);
        assert_eq!(rule(None, &two, &a), SelectionRule::CurrentDir);
        assert_eq!(rule(None, &one, outside), SelectionRule::OnlyRunning);
        assert_eq!(rule(None, &[], outside), SelectionRule::Default);
        let unopened = resolve_endpoint_for_project_with(None, None, &b, &one).unwrap();
        assert_eq!(unopened.rule, SelectionRule::Default);

        std::fs::write(
            env.dir.path().join("instances.json"),
            r#"{"active_id":"127.0.0.1:6499","entries":[]}"#,
        )
        .unwrap();
        let active = resolve_endpoint_with(None, None, None, &two, Some(&a)).unwrap();
        assert_eq!(active.rule, SelectionRule::ActiveInstance);
        assert_eq!(active.process, None);

        std::env::set_var("UNITY_PROJECT_ROOT", &b);
        assert_eq!(rule(None, &two, outside), SelectionRule::ProjectRootEnv);
        assert_eq!(rule(Some(&a), &two, outside), SelectionRule::ProjectPath);
    }

    #[test]
    fn player_selection_reports_its_rule() {
        use super::{resolve_endpoint_targeted, resolve_player_endpoint_with, EndpointKind};
        use crate::core::player_discovery::discover_players_in;
        use crate::core::player_discovery::tests::write_player_lock;
        let env = Isolated::new();
        let project = env.project("Game");
        let dir = env.dir.path().join("players");
        std::fs::create_dir_all(&dir).unwrap();
        write_player_lock(&dir, live_pid(), &project, 6410, now());
        let players = discover_players_in(&dir, now());
        let rule = |path: Option<&PathBuf>, cwd: &Path| {
            resolve_player_endpoint_with(path.cloned(), &players, Some(cwd))
                .unwrap()
                .rule
        };

        assert_eq!(rule(Some(&project), &dir), SelectionRule::ProjectPath);
        assert_eq!(rule(None, &project), SelectionRule::CurrentDir);
        assert_eq!(rule(None, &dir), SelectionRule::OnlyRunning);
        std::env::set_var("UNITY_PROJECT_ROOT", &project);
        assert_eq!(rule(None, &dir), SelectionRule::ProjectRootEnv);

        let device = resolve_endpoint_targeted(None, Some(7000), None, EndpointKind::Device);
        assert_eq!(
            device.unwrap().describe(),
            "device endpoint 127.0.0.1:7000 via --port"
        );
    }

    #[test]
    fn describe_names_the_project_and_pid_of_a_selected_editor() {
        let env = Isolated::new();
        let a = env.project("A");
        env.lock(&a, 6402);

        let value = resolve_endpoint_with(None, None, Some(a), &env.editors(), None).unwrap();

        let (project, pid) = value.process.clone().unwrap();
        assert_eq!(pid, live_pid());
        assert_eq!(
            value.describe(),
            format!(
                "editor endpoint 127.0.0.1:6402 via project path (project={project}, pid={pid})"
            )
        );
    }

    #[test]
    fn endpoint_kind_parses_editor_and_player() {
        use super::EndpointKind;
        assert_eq!(EndpointKind::parse("player"), Some(EndpointKind::Player));
        assert_eq!(EndpointKind::parse(" Editor "), Some(EndpointKind::Editor));
        assert_eq!(EndpointKind::parse("bogus"), None);
        assert_eq!(EndpointKind::Player.as_str(), "player");
    }

    #[test]
    fn player_target_selects_single_live_player() {
        use super::{resolve_player_endpoint_with, EndpointKind};
        use crate::core::player_discovery::tests::write_player_lock;
        use crate::core::player_discovery::{discover_players_in, PlayerTargetError};
        let _env = Isolated::new();
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("Game");
        std::fs::create_dir_all(project.join("Assets")).unwrap();
        write_player_lock(dir.path(), live_pid(), &project, 6410, now());
        let players = discover_players_in(dir.path(), now());

        let value = resolve_player_endpoint_with(None, &players, Some(dir.path())).unwrap();
        assert_eq!(value.port, 6410);
        assert_eq!(value.kind, EndpointKind::Player);

        let by_project =
            resolve_player_endpoint_with(Some(project.clone()), &players, None).unwrap();
        assert_eq!(by_project.port, 6410);

        let missing = resolve_player_endpoint_with(Some(dir.path().join("Other")), &players, None)
            .unwrap_err();
        assert_eq!(
            missing.downcast_ref::<PlayerTargetError>().unwrap().code(),
            "PLAYER_NOT_FOUND"
        );

        let none = resolve_player_endpoint_with(None, &[], Some(dir.path())).unwrap_err();
        assert_eq!(
            none.downcast_ref::<PlayerTargetError>().unwrap().code(),
            "PLAYER_NOT_FOUND"
        );
    }

    #[test]
    fn no_lockfiles_keeps_legacy_default() {
        let env = Isolated::new();
        let value = resolve_endpoint_with(None, None, None, &[], Some(env.dir.path())).unwrap();
        assert_eq!((value.host.as_str(), value.port), ("127.0.0.1", 6400));
    }
}
