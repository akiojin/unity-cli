use serde_json::{json, Value};
use std::{fs, process::Command};

#[test]
fn offline_registry_and_forget() {
    let dir = tempfile::tempdir().unwrap();
    let invoke = |args: &[&str]| {
        let r = Command::new(env!("CARGO_BIN_EXE_unity-cli"))
            .args(["--output", "json"])
            .args(args)
            .env("UNITY_CLI_NO_AUTO_UPDATE", "1")
            .env("UNITY_CLI_DEVICES_DIR", dir.path())
            .output()
            .unwrap();
        assert!(r.status.success(), "command failed: {args:?}");
        serde_json::from_slice::<Value>(&r.stdout).unwrap()["data"].clone()
    };
    let path = dir.path().join("fake-1.json");
    let record = json!({"schemaVersion":1,"kind":"device","serial":"fake-1","platform":"ios","transport":"usb","host":"127.0.0.1","package":"com.test","projectPath":"/demo","builtAt":"now","configuredPort":6400,"state":"ready","reason":"pong","authToken":"secret"});
    fs::write(&path, record.to_string()).unwrap();
    let result = invoke(&["devices"]);
    assert!(!result.to_string().contains("secret"));
    let entry = result
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["serial"] == "fake-1")
        .unwrap();
    assert_eq!(entry["state"], "unreachable");
    assert_eq!(
        invoke(&["--target", "device", "doctor"])["transport"],
        "usbmuxd"
    );
    invoke(&["devices", "forget", "fake-1", "--dry-run"]);
    assert!(path.exists());
    assert_eq!(invoke(&["devices", "forget", "fake-1"])["removed"], true);
    assert!(!path.exists());
}
