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
            .env("UNITY_CLI_ADB_PATH", dir.path().join("missing-adb"))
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
    let report = invoke(&["--device", "TEST595", "doctor"]);
    assert_eq!(report["data"]["transport"], "adb");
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

#[cfg(unix)]
#[test]
fn android_reuses_recreates_and_forgets_only_its_own_forward() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let adb = root.join("adb");
    fs::write(
        &adb,
        r#"#!/bin/sh
set -eu
if [ "$1" = devices ]; then
    printf 'ANDROID595 device usb:123\nOTHER595 device usb:234\n'
    exit 0
fi
[ "$1" = -s ] && [ "$2" = ANDROID595 ] || exit 1
shift 2
case "$*" in
    "shell pm list packages") echo package:org.example.game ;;
    "shell pidof org.example.game") echo 123 ;;
    "forward --list") cat mappings ;;
    "forward --no-rebind tcp:0 tcp:6400") p=$CLOSED ;;
    "forward --no-rebind tcp:0 tcp:6401") p=$OPEN ;;
    "forward --remove tcp:"*) grep -v "^ANDROID595 $3 " mappings > next && mv next mappings ;;
    *) exit 2 ;;
esac
if [ -n "${p:-}" ]; then
    echo "ANDROID595 tcp:$p $4" >>mappings
    echo "$4" >>created
    echo "$p"
fi
"#,
    )
    .unwrap();
    fs::set_permissions(&adb, fs::Permissions::from_mode(0o700)).unwrap();
    let record = root.join("game.json");
    fs::write(
        &record,
        json!({"platform":"android","package":"org.example.game","projectPath":root,
        "configuredPort":6400,"authToken":"fixture-token","builtAt":"now"})
        .to_string(),
    )
    .unwrap();
    fs::set_permissions(record, fs::Permissions::from_mode(0o600)).unwrap();
    let mappings = root.join("mappings");
    let other = "OTHER595 tcp:12345 tcp:6401\n";
    fs::write(&mappings, other).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let open = listener.local_addr().unwrap().port();
    let closed = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let worker = std::thread::spawn(move || {
        for _ in 0..3 {
            let (mut socket, _) = listener.accept().unwrap();
            for _ in 0..2 {
                let mut header = [0; 4];
                socket.read_exact(&mut header).unwrap();
                let mut raw = vec![0; u32::from_be_bytes(header) as usize];
                socket.read_exact(&mut raw).unwrap();
                let request: Value = serde_json::from_slice(&raw).unwrap();
                assert_eq!(request["authToken"], "fixture-token");
                let reply=json!({"id":request["id"],"status":"success","result":{"message":"pong","endpointKind":"player"}}).to_string();
                socket
                    .write_all(&(reply.len() as u32).to_be_bytes())
                    .unwrap();
                socket.write_all(reply.as_bytes()).unwrap();
            }
        }
    });
    let invoke = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_unity-cli"))
            .current_dir(&root)
            .args(["--output", "json"])
            .args(args)
            .env("UNITY_CLI_ADB_PATH", &adb)
            .env("UNITY_CLI_NO_AUTO_UPDATE", "1")
            .env("UNITY_CLI_BUILDS_DIR", &root)
            .env("UNITY_CLI_DEVICES_DIR", root.join("devices"))
            .env("OPEN", open.to_string())
            .env("CLOSED", closed.to_string())
            .env_remove("UNITY_PROJECT_ROOT")
            .output()
            .unwrap();
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(!text.contains("fixture-token"));
        assert!(output.status.success(), "{text}");
    };
    let ping = ["--device", "ANDROID595", "system", "ping"];
    invoke(&ping);
    invoke(&ping);
    fs::write(&mappings, other).unwrap();
    invoke(&ping);
    worker.join().unwrap();
    assert_eq!(
        fs::read_to_string(root.join("created")).unwrap(),
        "tcp:6400\ntcp:6401\ntcp:6401\n"
    );
    assert!(!fs::read_to_string(root.join("devices/ANDROID595.json"))
        .unwrap()
        .contains("fixture-token"));
    invoke(&["devices", "forget", "ANDROID595"]);
    assert_eq!(fs::read_to_string(mappings).unwrap(), other);
}
