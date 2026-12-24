use std::fs;
use std::path::{Path, PathBuf};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime};

use crate::core::managed_binaries::{
    auto_update_disabled, auto_update_disabled_by_env, binary_path_for, detect_rid,
    download_latest_binary, fetch_latest_release, install_dir_for, is_pinned_build,
    read_local_version_for, ManagedBinary,
};

const THROTTLE_SECS: u64 = 4 * 60 * 60; // 4 hours
/// How long a failed check waits before the next attempt. Short enough that an
/// exhausted GitHub rate limit (reset hourly) is retried soon after it clears,
/// long enough that a busy session neither repeats the request nor the warning
/// on every invocation.
const FAILURE_RETRY_SECS: u64 = 10 * 60;

/// Spawn a background thread that checks for updates and installs the latest
/// binary if a newer version is available.  Returns `None` when the check is
/// skipped (opt-out env, throttle, or error resolving paths).
pub fn maybe_self_update() -> Option<JoinHandle<()>> {
    if auto_update_disabled_by_env() {
        tracing::debug!("self-update skipped: UNITY_CLI_NO_AUTO_UPDATE=1");
        return None;
    }

    if is_pinned_build(crate::core::bridge::cli_version()) {
        tracing::debug!("self-update skipped: release-candidate build");
        return None;
    }

    let marker = last_check_path().ok()?;
    if is_throttled(&marker) {
        tracing::debug!("self-update skipped: last check within throttle window");
        return None;
    }

    // Read EditorPrefs only when a check is due, not on every invocation.
    if auto_update_disabled() {
        tracing::debug!("self-update skipped: auto-update is off in EditorPrefs");
        return None;
    }

    Some(thread::spawn(move || {
        if let Some(warning) = record_outcome(&marker, &run_update()) {
            eprintln!("{warning}");
        }
    }))
}

/// Record the result of an update check. Only a successful check starts the
/// regular throttle window; a failure is retried after `FAILURE_RETRY_SECS`
/// and returns the warning to show the user.
fn record_outcome(marker: &Path, result: &anyhow::Result<()>) -> Option<String> {
    let failure_marker = failure_marker_path(marker);
    match result {
        Ok(()) => {
            touch(marker);
            let _ = fs::remove_file(failure_marker);
            tracing::debug!("self-update check completed");
            None
        }
        Err(error) => {
            touch(&failure_marker);
            Some(format!(
                "warning: unity-cli update check failed: {error:#}. The next check runs in about {} minutes; `unity-cli cli doctor` shows the current state.",
                FAILURE_RETRY_SECS / 60
            ))
        }
    }
}

/// Print a one-time warning if `~/.cargo/bin/unity-cli` exists, which could
/// shadow the managed binary.
pub fn warn_cargo_conflict() {
    if let Some(home) = dirs::home_dir() {
        let cargo_bin = if cfg!(target_os = "windows") {
            home.join(".cargo/bin/unity-cli.exe")
        } else {
            home.join(".cargo/bin/unity-cli")
        };
        if cargo_bin.exists() {
            eprintln!(
                "warning: {} exists and may shadow the managed binary. \
                 Consider running `cargo uninstall unity-cli`.",
                cargo_bin.display()
            );
        }
    }
}

fn last_check_path() -> anyhow::Result<PathBuf> {
    Ok(install_dir_for(ManagedBinary::UnityCli)?.join("LAST_UPDATE_CHECK"))
}

fn failure_marker_path(marker: &Path) -> PathBuf {
    marker.with_file_name("LAST_UPDATE_CHECK_FAILED")
}

fn is_throttled(marker: &Path) -> bool {
    is_recent(marker, THROTTLE_SECS) || is_recent(&failure_marker_path(marker), FAILURE_RETRY_SECS)
}

fn is_recent(path: &Path, window_secs: u64) -> bool {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|age| age < Duration::from_secs(window_secs))
}

fn touch(path: &Path) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, b"");
}

fn run_update() -> anyhow::Result<()> {
    let latest = fetch_latest_release(ManagedBinary::UnityCli)?;
    let local = read_local_version_for(ManagedBinary::UnityCli);
    if local.as_deref() == Some(latest.version.as_str()) {
        tracing::debug!(
            "self-update: already at latest version {} (rid={})",
            latest.version,
            detect_rid()
        );
        return Ok(());
    }

    tracing::debug!(
        "self-update: upgrading from {:?} to {} (rid={})",
        local,
        latest.version,
        detect_rid()
    );
    let dest = binary_path_for(ManagedBinary::UnityCli)?;
    download_latest_binary(ManagedBinary::UnityCli, &latest, &dest)?;
    tracing::debug!("self-update: successfully installed {}", latest.version);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn maybe_self_update_skipped_when_opt_out_env_set() {
        let _guard = env_lock().lock().unwrap_or_else(|p| p.into_inner());
        let _env = EnvVarGuard::set("UNITY_CLI_NO_AUTO_UPDATE", "1");
        assert!(maybe_self_update().is_none());
    }

    #[test]
    fn maybe_self_update_skipped_when_auto_update_is_off_in_editor_prefs() {
        let _guard = env_lock().lock().unwrap_or_else(|p| p.into_inner());
        let _no_env = EnvVarGuard::unset("UNITY_CLI_NO_AUTO_UPDATE");
        let tmp = tempfile::TempDir::new().unwrap();
        let _tools_env = EnvVarGuard::set("UNITY_CLI_TOOLS_ROOT", tmp.path().to_str().unwrap());
        let _pref = crate::core::editor_prefs::test_support::set(
            crate::core::editor_prefs::AUTO_UPDATE_KEY,
            false,
        );
        // No recent-check marker: without the pref a check would start.
        assert!(maybe_self_update().is_none());
        assert!(!last_check_path().unwrap().exists());
    }

    #[test]
    fn warn_cargo_conflict_runs_without_panic() {
        warn_cargo_conflict();
    }

    #[test]
    fn touch_creates_parent_and_writes_marker() {
        let tmp = tempfile::TempDir::new().unwrap();
        let marker = tmp.path().join("nested/dir/LAST_CHECK");
        touch(&marker);
        assert!(marker.exists());
        assert!(marker.parent().unwrap().is_dir());
    }

    #[test]
    fn is_recent_returns_false_for_missing_path() {
        let tmp = tempfile::TempDir::new().unwrap();
        assert!(!is_recent(&tmp.path().join("nonexistent"), THROTTLE_SECS));
    }

    #[test]
    fn is_recent_returns_true_for_freshly_touched_file() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("recent");
        touch(&path);
        assert!(is_recent(&path, THROTTLE_SECS));
    }

    fn age_file(path: &Path, secs: u64) {
        let modified = SystemTime::now() - Duration::from_secs(secs);
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(modified)
            .unwrap();
    }

    #[test]
    fn failed_check_warns_and_does_not_start_the_regular_throttle() {
        let tmp = tempfile::TempDir::new().unwrap();
        let marker = tmp.path().join("LAST_UPDATE_CHECK");
        let result = Err(anyhow::anyhow!("HTTP 403 for https://api.github.com/x"));

        let warning = record_outcome(&marker, &result).expect("a failure must be reported");
        assert!(warning.starts_with("warning: unity-cli update check failed"));
        assert!(warning.contains("HTTP 403"), "{warning}");
        assert!(!marker.exists(), "a failed check must not touch the marker");

        // Only the short retry window applies, not the 4 hour one.
        assert!(is_throttled(&marker));
        age_file(&failure_marker_path(&marker), FAILURE_RETRY_SECS + 1);
        assert!(!is_throttled(&marker));
    }

    #[test]
    fn successful_check_touches_marker_and_clears_failure() {
        let tmp = tempfile::TempDir::new().unwrap();
        let marker = tmp.path().join("LAST_UPDATE_CHECK");
        record_outcome(&marker, &Err(anyhow::anyhow!("offline")));
        assert!(failure_marker_path(&marker).exists());

        assert!(record_outcome(&marker, &Ok(())).is_none());
        assert!(marker.exists());
        assert!(!failure_marker_path(&marker).exists());
        assert!(is_throttled(&marker));
    }

    #[test]
    fn last_check_path_uses_unity_cli_tools_root_env() {
        let _guard = env_lock().lock().unwrap_or_else(|p| p.into_inner());
        let tmp = tempfile::TempDir::new().unwrap();
        let _env = EnvVarGuard::set("UNITY_CLI_TOOLS_ROOT", tmp.path().to_str().unwrap());
        let path = last_check_path().unwrap();
        assert!(path.starts_with(tmp.path()));
        assert!(path.ends_with("LAST_UPDATE_CHECK"));
    }

    #[test]
    fn maybe_self_update_skips_when_recent_check_exists() {
        let _guard = env_lock().lock().unwrap_or_else(|p| p.into_inner());
        let _no_auto = EnvVarGuard::unset("UNITY_CLI_NO_AUTO_UPDATE");
        let tmp = tempfile::TempDir::new().unwrap();
        let _tools_env = EnvVarGuard::set("UNITY_CLI_TOOLS_ROOT", tmp.path().to_str().unwrap());
        let marker = last_check_path().unwrap();
        if let Some(parent) = marker.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&marker, b"").unwrap();
        assert!(maybe_self_update().is_none());
    }
}
