//! USB Player discovery state. Only a successful authenticated ping proves readiness.
use super::usbmux::Pairing;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    Ready,
    NotRunning,
    Unresponsive,
    Unreachable,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    Pong,
    Refused,
    Timeout,
    Disconnected,
    Unpaired,
    Unauthorized,
    Transport,
}

impl Reason {
    pub fn state(self) -> State {
        match self {
            Self::Pong => State::Ready,
            Self::Refused => State::NotRunning,
            Self::Timeout => State::Unresponsive,
            Self::Disconnected | Self::Unpaired | Self::Unauthorized | Self::Transport => {
                State::Unreachable
            }
        }
    }
    pub fn guidance(self) -> &'static str {
        match self {
            Self::Pong=>"Authenticated Player replied.",
            Self::Refused=>"No listener found. Install or open the signed development app.",
            Self::Timeout=>"No reply. The app may be suspended. Unlock the phone and bring it to the foreground.",
            Self::Disconnected=>"Connect the selected iPhone over USB.",
            Self::Unpaired=>"Unlock the iPhone and trust this computer.",
            Self::Unauthorized=>"Check the project and reinstall the matching signed development build.",
            Self::Transport=>"Check the USB connection and usbmuxd service.",
        }
    }
}

pub fn blocked(pairing: Option<Pairing>) -> Option<Reason> {
    match pairing {
        None => Some(Reason::Disconnected),
        Some(Pairing::Unpaired) => Some(Reason::Unpaired),
        Some(Pairing::Unknown | Pairing::Paired) => None,
    }
}

use super::editor_discovery::unix_now;
use super::usbmux::{normalized, Phone};
use anyhow::{ensure, Context, Result};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Metadata {
    pub package: String,
    pub project_path: PathBuf,
    pub configured_port: u16,
    pub built_at: String,
    #[serde(default)]
    pub bridge_version: String,
    #[serde(default)]
    pub unity_version: String,
    #[serde(default)]
    pub application_version: String,
    #[serde(default)]
    pub product_name: String,
}

// The credential is only read for the selected record. Never flatten
// arbitrary build JSON into a device entry or candidate.
#[derive(Debug, Clone)]
pub struct Build {
    pub metadata: Metadata,
    pub file: PathBuf,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    schema_version: u32,
    kind: String,
    platform: String,
    transport: String,
    pub serial: String,
    #[serde(flatten)]
    pub build: Metadata,
    pub host: String,
    pub port: Option<u16>,
    pub device_port: Option<u16>,
    pub state: State,
    pub reason: Reason,
    pub last_seen_at: Option<f64>,
}

pub fn directory(name: &str) -> Result<PathBuf> {
    let key = match name {
        "devices" => "UNITY_CLI_DEVICES_DIR",
        "builds" => "UNITY_CLI_BUILDS_DIR",
        _ => anyhow::bail!("Invalid registry"),
    };
    if let Some(dir) = crate::config::read_env(&[key]) {
        return Ok(dir.into());
    }
    Ok(dirs::home_dir()
        .context("No home directory")?
        .join(".unity-cli")
        .join(name))
}

fn records(dir: &Path) -> Result<Vec<PathBuf>> {
    if !dir.try_exists()? {
        return Ok(vec![]);
    }
    let mut paths = vec![];
    for file in fs::read_dir(dir)? {
        let f = file?;
        if f.file_type()?.is_file() && f.path().extension().is_some_and(|e| e == "json") {
            paths.push(f.path())
        }
    }
    paths.sort();
    Ok(paths)
}

pub fn read_builds(dir: &Path) -> Result<Vec<Build>> {
    records(dir)?
        .into_iter()
        .map(|file| {
            let metadata: Metadata = serde_json::from_slice(&fs::read(&file)?)
                .ok()
                .context("Invalid device build record")?;
            ensure!(
                !metadata.package.is_empty()
                    && metadata.project_path.is_absolute()
                    && (6400..=6420).contains(&metadata.configured_port),
                "Invalid device build metadata"
            );
            Ok(Build { metadata, file })
        })
        .collect()
}

pub fn read_entries(dir: &Path) -> Result<Vec<Entry>> {
    records(dir)?
        .into_iter()
        .map(|path| {
            let e: Entry =
                serde_json::from_slice(&fs::read(&path)?).context("Invalid device record")?;
            ensure!(
                path == entry_path(dir, &e.serial)?
                    && e.kind == "device"
                    && e.platform == "ios"
                    && e.transport == "usb"
                    && e.schema_version == 1,
                "Invalid device entry"
            );
            Ok(e)
        })
        .collect()
}

fn entry_path(dir: &Path, serial: &str) -> Result<PathBuf> {
    ensure!(
        !normalized(serial).is_empty()
            && serial.len() <= 128
            && serial
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-'),
        "Invalid device serial"
    );
    Ok(dir.join(format!("{serial}.json")))
}

pub fn forget(dir: &Path, serial: &str) -> Result<bool> {
    entry_path(dir, serial)?;
    for e in read_entries(dir)? {
        if normalized(&e.serial) == normalized(serial) {
            fs::remove_file(entry_path(dir, &e.serial)?)?;
            return Ok(true);
        }
    }
    Ok(false)
}

impl Entry {
    pub fn new(serial: &str, b: &Metadata) -> Self {
        Self {
            schema_version: 1,
            kind: "device".into(),
            platform: "ios".into(),
            transport: "usb".into(),
            serial: serial.into(),
            build: b.clone(),
            host: "127.0.0.1".into(),
            port: None,
            device_port: None,
            state: State::Unreachable,
            reason: Reason::Disconnected,
            last_seen_at: None,
        }
    }
    pub fn observe(&mut self, reason: Reason) {
        self.reason = reason;
        self.state = reason.state();
        if reason == Reason::Pong {
            self.last_seen_at = Some(unix_now())
        }
    }
    pub fn refresh_presence(&mut self, phones: &[Phone]) {
        let p = phones
            .iter()
            .find(|p| normalized(&p.serial) == normalized(&self.serial));
        if let Some(reason) = blocked(p.map(|p| p.pairing)) {
            self.observe(reason)
        }
    }
    pub fn save(&self, dir: &Path) -> Result<()> {
        let path = entry_path(dir, &self.serial)?;
        fs::create_dir_all(dir)?;
        let mut f = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&mut f, self)?;
        f.as_file().sync_all()?;
        f.persist(path)?;
        Ok(())
    }
}

use super::editor_discovery::normalize;
use serde_json::{json, Value};

#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct DeviceTargetError {
    pub code: &'static str,
    pub message: &'static str,
    pub candidates: Value,
}

impl DeviceTargetError {
    pub fn new(code: &'static str, message: &'static str) -> Self {
        Self {
            code,
            message,
            candidates: json!([]),
        }
    }
}

pub fn select_phone<'a>(
    phones: &'a [Phone],
    serial: Option<&str>,
) -> std::result::Result<&'a Phone, DeviceTargetError> {
    let mut matches = phones
        .iter()
        .filter(|p| serial.is_none_or(|s| normalized(s) == normalized(&p.serial)));
    let first = matches.next();
    if let (Some(p), None) = (first, matches.next()) {
        return Ok(p);
    }
    let (code, message) = if first.is_none() {
        ("DEVICE_NOT_FOUND", Reason::Disconnected.guidance())
    } else {
        (
            "AMBIGUOUS_DEVICE",
            "Multiple USB devices. Select one with --device <UDID>.",
        )
    };
    Err(DeviceTargetError {
        code,
        message,
        candidates: Value::Array(
            phones
                .iter()
                .map(|p| json!({"serial":p.serial,"pairing":p.pairing}))
                .collect(),
        ),
    })
}

pub fn select_build<'a>(
    builds: &'a [Build],
    project: Option<&Path>,
    cwd: Option<&Path>,
) -> std::result::Result<&'a Build, DeviceTargetError> {
    let mut options: Vec<_> = builds.iter().collect();
    if let Some(path) = project {
        let root = normalize(path);
        options.retain(|b| normalize(&b.metadata.project_path) == root);
    } else if let Some(path) = cwd {
        let cwd = normalize(path);
        let deepest = options
            .iter()
            .map(|b| normalize(&b.metadata.project_path))
            .filter(|p| cwd.starts_with(p))
            .max_by_key(|p| p.components().count());
        if let Some(root) = deepest {
            options.retain(|b| normalize(&b.metadata.project_path) == root)
        }
    }
    match options.as_slice(){
        [one]=>Ok(*one),
        []=>Err(DeviceTargetError::new("BUILD_NOT_FOUND","No matching iOS development build. Check --project-path or build the app.")),
        _=>Err(DeviceTargetError{code:"AMBIGUOUS_BUILD",message:"Multiple iOS builds. Select the project with --project-path.",candidates:Value::Array(options.iter().map(|b|json!({"projectPath":b.metadata.project_path,"builtAt":b.metadata.built_at})).collect())})
    }
}

impl Build {
    pub fn credential(&self) -> Result<String> {
        let f = fs::File::open(&self.file)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            ensure!(
                f.metadata()?.permissions().mode() & 0o077 == 0,
                "Build record must be private (0600)"
            );
        }
        #[derive(Deserialize)]
        struct Record {
            #[serde(flatten)]
            metadata: Metadata,
            #[serde(rename = "authToken")]
            token: String,
        }
        let record: Record = serde_json::from_reader(f)
            .ok()
            .context("Invalid iOS build credential")?;
        ensure!(
            record.metadata == self.metadata && !record.token.is_empty(),
            "Build changed during selection. Retry the command."
        );
        Ok(record.token)
    }
}

pub fn resolve(serial: Option<&str>, project: Option<&Path>) -> Result<(Phone, Build)> {
    let phones = super::usbmux::list()?;
    let device_env = crate::config::read_env(&["UNITY_CLI_DEVICE"]);
    let phone = select_phone(&phones, serial.or(device_env.as_deref()))?;
    if phone.pairing == Pairing::Unpaired {
        return Err(DeviceTargetError::new("DEVICE_UNPAIRED", Reason::Unpaired.guidance()).into());
    }
    let records = read_builds(&directory("builds")?)?;
    let root = crate::config::read_env(&["UNITY_PROJECT_ROOT"]).map(PathBuf::from);
    let cwd = std::env::current_dir().ok();
    let build = select_build(&records, project.or(root.as_deref()), cwd.as_deref())?;
    Ok((phone.clone(), build.clone()))
}

pub fn inventory(dir: &Path, discovery: Result<Vec<Phone>>) -> Result<Value> {
    let mut entries = read_entries(dir)?;
    let available = discovery.is_ok();
    let phones = discovery.unwrap_or_default();
    let mut items = vec![];
    for e in &mut entries {
        let p = phones
            .iter()
            .find(|p| normalized(&p.serial) == normalized(&e.serial));
        if available {
            e.refresh_presence(&phones)
        } else {
            e.observe(Reason::Transport)
        }
        let mut row = serde_json::to_value(&*e)?;
        row["connected"] = json!(p.is_some());
        row["pairing"] = json!(p.map_or(Pairing::Unknown, |p| p.pairing));
        row["guidance"] = json!(e.reason.guidance());
        row["cached"] = json!(true);
        items.push(row);
    }
    for p in phones {
        if entries
            .iter()
            .any(|e| normalized(&e.serial) == normalized(&p.serial))
        {
            continue;
        }
        let reason = blocked(Some(p.pairing));
        items.push(json!({"serial":p.serial,"platform":"ios","transport":"usb","connected":true,
            "cached":false,"pairing":p.pairing,"state":reason.map(Reason::state),"reason":reason,
            "guidance":reason.map_or("Run system ping to check the foreground Player.",Reason::guidance)}));
    }
    Ok(Value::Array(items))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn device_and_project_selection_is_fail_closed() {
        let phones = ["abc-1", "def"].map(|s| Phone {
            id: 1,
            serial: s.into(),
            pairing: Pairing::Unknown,
        });
        assert_eq!(
            select_phone(&[], None).unwrap_err().code,
            "DEVICE_NOT_FOUND"
        );
        assert_eq!(
            select_phone(&phones, None).unwrap_err().code,
            "AMBIGUOUS_DEVICE"
        );
        assert_eq!(select_phone(&phones, Some("ABC1")).unwrap().serial, "abc-1");
        assert!(select_phone(&phones, Some("wrong")).is_err());
        assert_eq!(select_phone(&phones[..1], None).unwrap().serial, "abc-1");
        let builds=["/game","/game/nested"].map(|s|Build{file:PathBuf::from("hidden"),metadata:serde_json::from_value(serde_json::json!({"package":"same.id","projectPath":s,"configuredPort":6400,"builtAt":"today"})).unwrap()});
        let found = select_build(&builds, None, Some(Path::new("/game/nested/Assets"))).unwrap();
        assert_eq!(found.metadata.project_path, Path::new("/game/nested"));
        assert!(
            select_build(&builds, Some(Path::new("/wrong")), Some(Path::new("/game"))).is_err()
        );
        assert_eq!(
            select_build(&builds, Some(Path::new("/game")), None)
                .unwrap()
                .metadata
                .project_path,
            Path::new("/game")
        );
        let err = select_build(&builds, None, None).unwrap_err();
        assert_eq!(err.code, "AMBIGUOUS_BUILD");
        assert!(!err.candidates.to_string().contains("same.id"));
        assert!(!err.candidates.to_string().contains("hidden"));
    }
    #[test]
    fn registry_does_not_copy_secrets_or_forget_last_seen() {
        let tmp = tempfile::tempdir().unwrap();
        let builds = tmp.path().join("builds");
        std::fs::create_dir(&builds).unwrap();
        let mut f = tempfile::NamedTempFile::new_in(&builds).unwrap();
        serde_json::to_writer(
            &mut f,
            &serde_json::json!({
                "package": "a.b", "projectPath": tmp.path().join("game"),
                "configuredPort": 6400, "authToken": "do-not-print", "builtAt": "yesterday"
            }),
        )
        .unwrap();
        f.persist(builds.join("game.json")).unwrap();
        let b = read_builds(&builds).unwrap().pop().unwrap();
        assert_eq!(b.credential().unwrap(), "do-not-print");
        let mut mismatch = b.clone();
        mismatch.metadata.package = "other".to_owned();
        assert!(mismatch.credential().is_err());
        assert!(!format!("{b:?}").contains("do-not-print"));
        let dir = tmp.path().join("devices");
        let mut entry = Entry::new("ABC-123", &b.metadata);
        entry.observe(Reason::Pong);
        entry.save(&dir).unwrap();
        let previous = read_entries(&dir).unwrap().pop().unwrap();
        entry.refresh_presence(&[Phone {
            id: 1,
            serial: "abc123".into(),
            pairing: Pairing::Unpaired,
        }]);
        assert_eq!(entry.reason, Reason::Unpaired);
        entry.refresh_presence(&[]);
        assert_eq!(entry.reason, Reason::Disconnected);
        entry.observe(Reason::Timeout);
        entry.save(&dir).unwrap();
        assert_eq!(entry.last_seen_at, previous.last_seen_at);
        let data = std::fs::read_to_string(dir.join("ABC-123.json")).unwrap();
        assert!(!data.contains("authToken") && !data.contains("do-not-print"));
        assert!(data.contains("unresponsive"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(dir.join("ABC-123.json"))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
        }
        assert!(forget(&dir, "../bad").is_err());
        assert!(forget(&dir, "abc123").unwrap());
        assert!(read_entries(&dir).unwrap().is_empty());
    }
    #[test]
    fn observations_do_not_infer_exit_or_trust() {
        assert_eq!(blocked(None), Some(Reason::Disconnected));
        assert_eq!(blocked(Some(Pairing::Unpaired)), Some(Reason::Unpaired));
        for p in [Pairing::Paired, Pairing::Unknown] {
            assert_eq!(blocked(Some(p)), None);
        }
        assert_eq!(Reason::Pong.state(), State::Ready);
        assert_eq!(Reason::Refused.state(), State::NotRunning);
        assert_eq!(Reason::Timeout.state(), State::Unresponsive);
        assert_eq!(Reason::Unpaired.state(), State::Unreachable);
        assert_eq!(Reason::Unauthorized.state(), State::Unreachable);
        assert_eq!(Reason::Disconnected.state(), State::Unreachable);
        assert_eq!(
            serde_json::to_string(&State::NotRunning).unwrap(),
            r#""not-running""#
        );
    }
}
