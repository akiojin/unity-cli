//! Isolate fake discovery and private records in a child test process.
//! UNITY_CLI_TEST_PLAYER_LOCK optionally substitutes a real local Standalone Player.
use crate::cli::Cli;
use clap::Parser;
use serde_json::{json, Value};
use std::{
    env, fs,
    io::{Read, Write},
    net::TcpListener,
    os::unix::fs::OpenOptionsExt,
    process::Command,
};

#[tokio::test]
async fn device_through_standalone() {
    if env::var_os("UNITY_CLI_TEST_FORWARD").is_some() {
        let cli = Cli::parse_from([
            "unity-cli",
            "--device",
            "TEST-595",
            "--output",
            "json",
            "system",
            "ping",
        ]);
        crate::app::runner::run_with_cli(cli).await.unwrap();
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let player = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let (port, token) = match env::var_os("UNITY_CLI_TEST_PLAYER_LOCK") {
        Some(path) => {
            let record: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
            assert_eq!(record["kind"], "player");
            assert_eq!(record["host"], "127.0.0.1");
            (
                u16::try_from(record["port"].as_u64().unwrap()).unwrap(),
                record["authToken"].as_str().unwrap().to_owned(),
            )
        }
        None => {
            let port = player.local_addr().unwrap().port();
            std::thread::spawn(move || {
                let (mut stream, _) = player.accept().unwrap();
                // Reachability probe and requested command share one authenticated connection.
                for _ in 0..2 {
                    let mut size = [0; 4];
                    stream.read_exact(&mut size).unwrap();
                    let mut body = vec![0; u32::from_be_bytes(size) as usize];
                    stream.read_exact(&mut body).unwrap();
                    let request: Value = serde_json::from_slice(&body).unwrap();
                    assert_eq!(request["type"], "ping");
                    assert_eq!(request["authToken"], "mock-secret");
                    let reply=json!({"id":request["id"],"status":"success","result":{"message":"pong","endpointKind":"player"}}).to_string();
                    stream
                        .write_all(&(reply.len() as u32).to_be_bytes())
                        .unwrap();
                    stream.write_all(reply.as_bytes()).unwrap();
                }
            });
            (port, "mock-secret".to_owned())
        }
    };
    let file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(root.join("game.json"))
        .unwrap();
    serde_json::to_writer(file,&json!({"projectPath":root,"package":"test.ios","builtAt":"now","configuredPort":6400,"authToken":token})).unwrap();
    let result = Command::new(env::current_exe().unwrap())
        .args([
            "--exact",
            "core::device_e2e::device_through_standalone",
            "--nocapture",
        ])
        .env_clear()
        .env("UNITY_CLI_TEST_FORWARD", port.to_string())
        .env("UNITY_CLI_NO_AUTO_UPDATE", "1")
        .env("UNITY_PROJECT_ROOT", &root)
        .env("UNITY_CLI_BUILDS_DIR", &root)
        .env("UNITY_CLI_DEVICES_DIR", root.join("devices"))
        .output()
        .unwrap();
    let stdout = String::from_utf8(result.stdout).unwrap();
    assert!(!stdout.contains(&token) && !String::from_utf8_lossy(&result.stderr).contains(&token));
    assert!(
        result.status.success() && stdout.contains("pong"),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let entry = fs::read_to_string(root.join("devices/TEST-595.json")).unwrap();
    assert!(!entry.contains(&token) && !entry.contains("authToken"));
    let record: Value = serde_json::from_str(&entry).unwrap();
    assert_eq!(record["devicePort"], 6401);
    assert_eq!(record["state"], "ready");
}
