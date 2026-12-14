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

#[cfg(unix)]
#[test]
fn android_discovery_distinguishes_authorization_and_missing_adb() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let adb = dir.path().join("adb");
    let invoke = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_unity-cli"))
            .args(["--output", "json"])
            .args(args)
            .env("UNITY_CLI_NO_AUTO_UPDATE", "1")
            .env("UNITY_CLI_ADB_PATH", &adb)
            .env("UNITY_CLI_DEVICES_DIR", dir.path())
            .output()
            .unwrap();
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    let doctor = ["--target", "device", "doctor"];
    assert_eq!(invoke(&doctor)["data"]["adb"]["available"], false);
    fs::write(
        &adb,
        "#!/bin/sh\nprintf 'List of devices attached\\nTEST595 unauthorized\\nSECOND offline\\n'\n",
    )
    .unwrap();
    fs::set_permissions(&adb, fs::Permissions::from_mode(0o700)).unwrap();
    let report = invoke(&doctor);
    assert_eq!(report["data"]["adb"]["available"], true);
    let rows = report["data"]["devices"].as_array().unwrap();
    let phone = rows.iter().find(|v| v["serial"] == "TEST595").unwrap();
    assert_eq!(phone["state"], "unreachable");
    assert!(phone["guidance"].as_str().unwrap().contains("RSA"));
    let err = invoke(&["--device", "TEST595", "system", "ping"]);
    assert_eq!(err["errors"][0]["code"], "DEVICE_UNAUTHORIZED");
    let err = invoke(&["--device", "SECOND", "system", "ping"]);
    assert_eq!(err["errors"][0]["code"], "DEVICE_OFFLINE");
}
