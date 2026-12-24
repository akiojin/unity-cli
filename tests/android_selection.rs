#![cfg(unix)]

use serde_json::{json, Value};
use std::{
    fs,
    io::{Read, Write},
    net::TcpListener,
    os::unix::fs::PermissionsExt,
    process::Command,
    sync::mpsc,
    time::Duration,
};

fn player(id: &'static str) -> (u16, mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut socket = stream.unwrap();
            let mut header = [0; 4];
            while socket.read_exact(&mut header).is_ok() {
                let mut buf = vec![0; u32::from_be_bytes(header) as usize];
                socket.read_exact(&mut buf).unwrap();
                let req: Value = serde_json::from_slice(&buf).unwrap();
                let method = req["type"].as_str().unwrap();
                if tx.send(method.to_owned()).is_err() {
                    return;
                }
                if id == "silent" {
                    std::thread::sleep(Duration::from_secs(2));
                    break;
                }
                let reply = if req["authToken"] != format!("secret-{id}") || req["params"]["deny"] == true {
                    json!({"id":req["id"],"status":"error","code":"UNAUTHORIZED","error":"Denied"})
                } else {
                    let result = match method {
                        "ping"=>json!({"message":"pong","endpointKind":"player","bridgeVersion":"1"}),
                        "list_tools"=>json!({"tools":[{
                            "name":"get_hierarchy","description":"scene","mutating":false,
                            "executor":"remote","params_schema":{"type":"object","properties":{"deny":{"type":"boolean"}}},
                            "response_schema":{},"source":"builtin"
                        }]}),
                        "get_hierarchy"=>json!({"scene":format!("scene-{id}")}),
                        _ => panic!("unexpected method {method}")
                    };
                    json!({"id":req["id"],"status":"success","result":result})
                }.to_string();
                socket
                    .write_all(&(reply.len() as u32).to_be_bytes())
                    .unwrap();
                socket.write_all(reply.as_bytes()).unwrap();
            }
        }
    });
    (port, rx)
}

#[test]
fn android_selects_one_player_and_stops_on_failure() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let adb = root.join("adb");
    fs::write(
        &adb,
        r#"#!/bin/sh
set -eu
if [ "$1" = devices ]; then echo 'USB689 device usb:123'; exit; fi
[ "$1 $2" = "-s USB689" ]
shift 2
case "$*" in
"shell pm list packages") printf 'package:app.a\npackage:app.b\n' ;;
"shell pidof app.a") [ ! -f stopped ] && echo 12 ;;
"shell pidof app.b") echo 13 ;;
"forward --list") cat mappings ;;
"forward --remove tcp:"*)
    grep -v "^USB689 $3 " mappings > next && mv next mappings
    if [ -f rotate ]; then mv rotate b.json; fi ;;
"forward --no-rebind tcp:0 tcp:"*)
    echo "$4" >> created
    case "$4" in
        tcp:6400) p=$FIRST ;;
        tcp:6401) p=$SECOND ;;
        tcp:6420) p=$SILENT ;;
        *) exit 1 ;;
    esac
    if grep -q " tcp:$p " mappings; then exit 1; fi
    echo "USB689 tcp:$p $4" >> mappings
    echo "$p" ;;
*) exit 1 ;;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(&adb, fs::Permissions::from_mode(0o700)).unwrap();
    for id in ["a", "b"] {
        let path = root.join(format!("{id}.json"));
        let record = json!({
            "platform":"android", "package":format!("app.{id}"), "projectPath":root.join(id),
            "configuredPort":6400, "builtAt":"now", "bridgeVersion":"1", "authToken":format!("secret-{id}")
        });
        fs::write(&path, record.to_string()).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    }
    let (a, ra) = player("a");
    let (b, rb) = player("b");
    let (silent, rs) = player("silent");
    let mappings = root.join("mappings");
    let saved = "USB689 tcp:1234 tcp:6400\nOTHER tcp:1235 tcp:6401\n";
    fs::write(&mappings, saved).unwrap();
    let invoke = |ports: [u16; 2], flags: &[&str], command: &[&str], success: bool| {
        let out = Command::new(env!("CARGO_BIN_EXE_unity-cli"))
            .current_dir(&root)
            .args([
                "--output",
                "json",
                "--device",
                "USB689",
                "--timeout-ms",
                "800",
            ])
            .args(flags)
            .args(command)
            .env("UNITY_CLI_NO_AUTO_UPDATE", "1")
            .env("UNITY_CLI_ADB_PATH", &adb)
            .env("UNITY_CLI_DEVICES_DIR", root.join("devices"))
            .env("UNITY_CLI_BUILDS_DIR", &root)
            .env("FIRST", ports[0].to_string())
            .env("SECOND", ports[1].to_string())
            .env("SILENT", silent.to_string())
            .env_remove("UNITY_PROJECT_ROOT")
            .env_remove("UNITY_CLI_PORT")
            .env_remove("UNITY_CLI_HOST")
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(!text.contains("secret-"));
        assert_eq!(out.status.success(), success, "{text}");
        text
    };
    let ping = &["system", "ping"];
    fn select<'a>(id: &'a str, port: &'a str) -> [&'a str; 4] {
        ["--device-package", id, "--device-port", port]
    }
    let created = root.join("created");
    for args in [
        &["--device-package", "app.b"][..],
        &["--device-port", "6401"],
        &select("app.b", "6421"),
        &select("missing", "6401"),
        &[
            "--device-package",
            "app.b",
            "--device-port",
            "6401",
            "--project-path",
            "/wrong",
        ],
        &[
            "--device-package",
            "app.b",
            "--device-port",
            "6401",
            "--port",
            "6401",
        ],
    ] {
        invoke([a, b], args, ping, false);
    }
    assert!(invoke([a, b], &[], ping, false).contains("--device-package"));
    fs::copy(root.join("b.json"), root.join("duplicate.json")).unwrap();
    assert!(invoke([a, b], &select("app.b", "6401"), ping, false).contains("AMBIGUOUS_BUILD"));
    fs::remove_file(root.join("duplicate.json")).unwrap();
    assert!(!created.exists());
    let target = select("app.b", "6401");
    invoke([a, b], &target, ping, true);
    invoke([a, b], &target, &["tool", "list"], true);
    let scene = &["raw", "get_hierarchy", "--json", "{}"];
    assert!(invoke([a, b], &target, scene, true).contains("scene-b"));
    assert_eq!(
        rb.try_iter().collect::<Vec<_>>(),
        [
            "ping",
            "ping",
            "ping",
            "ping",
            "list_tools",
            "ping",
            "ping",
            "list_tools",
            "ping",
            "get_hierarchy"
        ]
    );
    assert_eq!(ra.try_iter().count(), 0);
    let batch =
        r#"[{"tool":"get_hierarchy","params":{"deny":true}},{"tool":"get_hierarchy","params":{}}]"#;
    assert!(invoke([a, b], &target, &["batch", "--json", batch], false).contains("UNAUTHORIZED"));
    assert_eq!(
        rb.try_iter().collect::<Vec<_>>(),
        ["ping", "ping", "list_tools", "ping", "get_hierarchy"]
    );
    assert_eq!(fs::read_to_string(&mappings).unwrap(), saved);
    assert!(!root.join("devices/USB689.json").exists());
    assert!(invoke([a, b], &select("app.b", "6400"), ping, false).contains("UNAUTHORIZED"));
    assert_eq!(ra.try_iter().collect::<Vec<_>>(), ["ping"]);
    assert!(invoke([a, b], &select("app.b", "6420"), ping, false).contains("DEVICE_UNRESPONSIVE"));
    assert_eq!(rs.try_iter().collect::<Vec<_>>(), ["ping"]);
    assert_eq!(rb.try_iter().count(), 0);
    assert_eq!(fs::read_to_string(&mappings).unwrap(), saved);

    // An unknown listener on 6400 rejects the only known Player's credential.
    fs::write(root.join("stopped"), "").unwrap();
    fs::remove_file(&created).unwrap();
    let project = root.join("b");
    let automatic = ["--project-path", project.to_str().unwrap()];
    assert!(invoke([a, b], &automatic, ping, false).contains("UNAUTHORIZED"));
    assert_eq!(fs::read_to_string(&created).unwrap(), "tcp:6400\n");
    assert_eq!(ra.try_iter().collect::<Vec<_>>(), ["ping"]);
    assert_eq!(rb.try_iter().count(), 0);
    let record = root.join("devices/USB689.json");
    let old = fs::read_to_string(&record).unwrap();
    assert!(!old.contains("secret-"));
    let before = fs::read_to_string(&mappings).unwrap();
    // The saved forward still owns its host port. adb allocates a new one.
    let (a, new_a) = player("a");
    let other_project = root.join("a");
    assert!(invoke(
        [a, b],
        &["--project-path", other_project.to_str().unwrap()],
        ping,
        false
    )
    .contains("--device-package"));
    assert!(invoke([a, b], &select("app.a", "6400"), ping, false).contains("DEVICE_NOT_RUNNING"));
    assert_eq!(fs::read_to_string(&created).unwrap(), "tcp:6400\n");
    fs::remove_file(root.join("stopped")).unwrap();
    assert!(invoke([a, b], &target, scene, true).contains("scene-b"));
    for (id, port) in [("a", "6401"), ("b", "6400"), ("a", "6401")] {
        let result = invoke([b, a], &select(&format!("app.{id}"), port), scene, true);
        assert!(result.contains(&format!("scene-{id}")));
    }
    assert_eq!(fs::read_to_string(record).unwrap(), old);
    assert_eq!(new_a.try_iter().filter(|m| m == "get_hierarchy").count(), 2);
    assert_eq!(rb.try_iter().filter(|m| m == "get_hierarchy").count(), 2);
    assert_eq!(fs::read_to_string(mappings).unwrap(), before);

    // Replacing only the credential between discovery and execution must stop
    // the second connection even when all public metadata is unchanged.
    let rotate = root.join("rotate");
    let original = fs::read_to_string(root.join("b.json")).unwrap();
    fs::write(&rotate, original.replace("secret-b", "secret-new")).unwrap();
    fs::set_permissions(&rotate, fs::Permissions::from_mode(0o600)).unwrap();
    assert!(invoke([a, b], &target, scene, false).contains("build changed"));
    assert_eq!(
        rb.try_iter().collect::<Vec<_>>(),
        ["ping", "ping", "list_tools"]
    );
    assert_eq!(fs::read_to_string(root.join("mappings")).unwrap(), before);

    // A single installed player still discovers 6400 and can forget it.
    fs::remove_file(root.join("a.json")).unwrap();
    fs::write(root.join("b.json"), original).unwrap();
    fs::remove_file(root.join("devices/USB689.json")).unwrap();
    invoke([b, a], &[], ping, true);
    assert_eq!(rb.try_iter().collect::<Vec<_>>(), ["ping", "ping"]);
    invoke([b, a], &[], &["devices", "forget", "USB689"], true);
    assert_eq!(fs::read_to_string(root.join("mappings")).unwrap(), before);
}
