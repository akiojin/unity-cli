//! Unity Player discovery through the lockfiles the Runtime Bridge writes
//! per Player process (`<players dir>/<pid>.json`), mirroring
//! [`super::editor_discovery`] but in a separate directory so Editor
//! selection invariants never mix Players in (Issue #577, design §4.1).

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::editor_discovery::{normalize, pid_alive, unix_now, HEARTBEAT_STALE_SECS};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerLock {
    pub pid: u32,
    pub project_path: String,
    pub host: String,
    pub port: u16,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub configured_port: Option<u16>,
    #[serde(default)]
    pub unity_version: Option<String>,
    #[serde(default)]
    pub bridge_version: Option<String>,
    #[serde(default)]
    pub application_version: Option<String>,
    #[serde(default)]
    pub product_name: Option<String>,
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub heartbeat_at: f64,
}

#[derive(Debug, Clone)]
pub struct DiscoveredPlayer {
    pub lock: PlayerLock,
    pub lockfile: PathBuf,
    pub stale_reason: Option<String>,
}

impl DiscoveredPlayer {
    pub fn is_live(&self) -> bool {
        self.stale_reason.is_none()
    }

    pub fn candidate_json(&self) -> Value {
        json!({
            "projectPath": self.lock.project_path,
            "host": self.lock.host,
            "port": self.lock.port,
            "pid": self.lock.pid,
            "unityVersion": self.lock.unity_version,
            "applicationVersion": self.lock.application_version,
            "productName": self.lock.product_name,
            "state": self.lock.state,
            "kind": "player",
        })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum PlayerTargetError {
    #[error("{message}")]
    Ambiguous {
        message: String,
        candidates: Vec<DiscoveredPlayer>,
    },
    #[error("{message}")]
    NotFound {
        message: String,
        candidates: Vec<DiscoveredPlayer>,
    },
}

impl PlayerTargetError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Ambiguous { .. } => "AMBIGUOUS_PLAYER",
            Self::NotFound { .. } => "PLAYER_NOT_FOUND",
        }
    }

    pub fn exit_code(&self) -> i32 {
        match self {
            Self::Ambiguous { .. } => super::editor_discovery::AMBIGUOUS_EDITOR_EXIT_CODE,
            Self::NotFound { .. } => 7,
        }
    }

    pub fn to_json(&self) -> Value {
        let (message, candidates) = match self {
            Self::Ambiguous {
                message,
                candidates,
            }
            | Self::NotFound {
                message,
                candidates,
            } => (message, candidates),
        };
        json!({
            "success": false,
            "error": { "code": self.code(), "message": message },
            "data": {
                "candidates": candidates.iter().map(DiscoveredPlayer::candidate_json).collect::<Vec<_>>()
            }
        })
    }
}

pub fn players_dir() -> Result<PathBuf> {
    if let Some(raw) = crate::core::config::read_env(&["UNITY_CLI_PLAYERS_DIR"]) {
        return Ok(PathBuf::from(raw));
    }
    let home = dirs::home_dir().ok_or_else(|| anyhow!("Unable to resolve home directory"))?;
    Ok(home.join(".unity-cli").join("players"))
}

pub fn discover_players() -> Vec<DiscoveredPlayer> {
    let Ok(dir) = players_dir() else {
        return Vec::new();
    };
    discover_players_in(&dir, unix_now())
}

pub(crate) fn discover_players_in(dir: &Path, now: f64) -> Vec<DiscoveredPlayer> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut players: Vec<DiscoveredPlayer> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("json"))
        .filter_map(|path| {
            let raw = fs::read_to_string(&path).ok()?;
            let lock: PlayerLock = serde_json::from_str(&raw).ok()?;
            // A lockfile that does not claim to be a Player is not ours:
            // the players/ directory is dedicated, but a stray Editor-shaped
            // file must never be routed to as a Player.
            if lock.kind.as_deref() != Some("player") {
                return None;
            }
            let stale_reason = stale_reason(&lock, now);
            Some(DiscoveredPlayer {
                lock,
                lockfile: path,
                stale_reason,
            })
        })
        .collect();
    players.sort_by(|a, b| {
        a.lock
            .project_path
            .cmp(&b.lock.project_path)
            .then(a.lock.port.cmp(&b.lock.port))
    });
    players
}

fn stale_reason(lock: &PlayerLock, now: f64) -> Option<String> {
    if !pid_alive(lock.pid) {
        return Some(format!("process {} is not running", lock.pid));
    }
    let age = now - lock.heartbeat_at;
    if age > HEARTBEAT_STALE_SECS {
        return Some(format!("heartbeat is {age:.0}s old"));
    }
    None
}

/// Live Players whose project contains `path`, deepest project wins
/// (same rule as Editor selection).
pub fn select_players_for_path<'a>(
    players: &'a [DiscoveredPlayer],
    path: &Path,
) -> Vec<&'a DiscoveredPlayer> {
    let target = normalize(path);
    let matches: Vec<(usize, &DiscoveredPlayer)> = players
        .iter()
        .filter(|player| player.is_live())
        .filter_map(|player| {
            let project = normalize(Path::new(&player.lock.project_path));
            target
                .starts_with(&project)
                .then_some((project.components().count(), player))
        })
        .collect();
    let Some(deepest) = matches.iter().map(|(depth, _)| *depth).max() else {
        return Vec::new();
    };
    matches
        .into_iter()
        .filter(|(depth, _)| *depth == deepest)
        .map(|(_, player)| player)
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::core::editor_discovery::tests::{dead_pid, live_pid};

    pub(crate) fn write_player_lock(
        dir: &Path,
        pid: u32,
        project: &Path,
        port: u16,
        heartbeat_at: f64,
    ) {
        fs::create_dir_all(dir).unwrap();
        let lock = json!({
            "schemaVersion": 1,
            "kind": "player",
            "pid": pid,
            "projectPath": project.to_string_lossy(),
            "host": "127.0.0.1",
            "port": port,
            "configuredPort": 6400,
            "unityVersion": "6000.3.25f1",
            "bridgeVersion": "0.19.1",
            "applicationVersion": "1.2.3",
            "productName": "SampleGame",
            "state": "ready",
            "heartbeatAt": heartbeat_at,
        });
        fs::write(dir.join(format!("{pid}.json")), lock.to_string()).unwrap();
    }

    #[test]
    fn discover_reads_player_lockfiles_and_skips_garbage_and_non_player() {
        let dir = tempfile::tempdir().unwrap();
        write_player_lock(
            dir.path(),
            live_pid(),
            &dir.path().join("Game"),
            6405,
            unix_now(),
        );
        fs::write(dir.path().join("broken.json"), "{not json").unwrap();
        // Editor-shaped lockfile without kind=player must be ignored.
        fs::write(
            dir.path().join("editor.json"),
            json!({"pid": live_pid(), "projectPath": "/x", "host": "127.0.0.1", "port": 6400, "heartbeatAt": unix_now()}).to_string(),
        )
        .unwrap();

        let players = discover_players_in(dir.path(), unix_now());

        assert_eq!(players.len(), 1);
        assert_eq!(players[0].lock.port, 6405);
        assert_eq!(
            players[0].lock.application_version.as_deref(),
            Some("1.2.3")
        );
        assert_eq!(players[0].lock.product_name.as_deref(), Some("SampleGame"));
        assert!(players[0].is_live());
    }

    #[test]
    fn dead_or_stale_player_is_not_live() {
        let dir = tempfile::tempdir().unwrap();
        let now = unix_now();
        write_player_lock(dir.path(), dead_pid(), &dir.path().join("A"), 6400, now);
        write_player_lock(
            dir.path(),
            live_pid(),
            &dir.path().join("B"),
            6401,
            now - HEARTBEAT_STALE_SECS - 1.0,
        );

        let players = discover_players_in(dir.path(), now);

        assert_eq!(players.len(), 2);
        assert!(players.iter().all(|player| !player.is_live()));
    }

    #[test]
    fn select_players_for_path_prefers_deepest_live_project() {
        let dir = tempfile::tempdir().unwrap();
        let outer = dir.path().join("Outer");
        let inner = outer.join("Nested").join("Inner");
        for path in [&outer, &inner] {
            fs::create_dir_all(path.join("Assets")).unwrap();
        }
        let locks = dir.path().join("locks");
        write_player_lock(&locks, live_pid(), &outer, 6400, unix_now());
        write_player_lock(&locks, live_pid(), &inner, 6401, unix_now());
        let players = discover_players_in(&locks, unix_now());

        let deep = select_players_for_path(&players, &inner.join("Assets"));
        assert_eq!(deep.len(), 1);
        assert_eq!(deep[0].lock.port, 6401);
        assert!(select_players_for_path(&players, dir.path()).is_empty());
    }

    #[test]
    fn player_error_json_uses_player_codes() {
        let dir = tempfile::tempdir().unwrap();
        write_player_lock(
            dir.path(),
            live_pid(),
            &dir.path().join("A"),
            6400,
            unix_now(),
        );
        let players = discover_players_in(dir.path(), unix_now());
        let error = PlayerTargetError::NotFound {
            message: "none".into(),
            candidates: players,
        };
        assert_eq!(error.code(), "PLAYER_NOT_FOUND");
        assert_eq!(error.exit_code(), 7);
        let value = error.to_json();
        assert_eq!(value["data"]["candidates"][0]["kind"], "player");
        assert_eq!(
            value["data"]["candidates"][0]["applicationVersion"],
            "1.2.3"
        );
    }
}
