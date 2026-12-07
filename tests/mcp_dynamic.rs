use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};

struct Editor {
    port: u16,
    published: Arc<AtomicBool>,
    calls: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Editor {
    fn new() -> Self {
        Self::with_catalog(None)
    }

    fn with_catalog(catalog: Option<Value>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let published = Arc::new(AtomicBool::new(true));
        let calls = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (active, invocations, done) = (published.clone(), calls.clone(), stop.clone());
        let worker = std::thread::spawn(move || {
            while !done.load(Ordering::SeqCst) {
                let (mut socket, _) = match listener.accept() {
                    Ok(connection) => connection,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    Err(error) => panic!("accept: {error}"),
                };
                socket.set_nonblocking(false).unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                loop {
                    let mut header = [0; 4];
                    if socket.read_exact(&mut header).is_err() {
                        break;
                    }
                    let mut bytes = vec![0; u32::from_be_bytes(header) as usize];
                    socket.read_exact(&mut bytes).unwrap();
                    let request: Value = serde_json::from_slice(&bytes).unwrap();
                    let data = match request["type"].as_str().unwrap() {
                        "list_tools" => {
                            let tools = catalog.clone().unwrap_or_else(|| {
                                if active.load(Ordering::SeqCst) {
                                    json!([{
                                    "name":"mcp_probe_444", "description":"Project tool", "mutating":true,
                                    "executor":"remote", "source":"custom", "response_schema":{},
                                    "params_schema":{"type":"object","properties":{"name":{"type":"string"}},"required":["name"]}
                                    }])
                                } else {
                                    json!([])
                                }
                            });
                            json!({"tools":tools})
                        }
                        "mcp_probe_444" => {
                            invocations.fetch_add(1, Ordering::SeqCst);
                            json!({"created":request["params"]["name"]})
                        }
                        "ping" if catalog.is_some() => {
                            json!({"message":"pong","endpointKind":"player"})
                        }
                        "ping" => json!({"message":"pong"}),
                        "get_logs" => json!({"count":0,"logs":[]}),
                        name => panic!("unexpected tool {name}"),
                    };
                    let bytes =
                        serde_json::to_vec(&json!({"status":"success","result":data})).unwrap();
                    if socket
                        .write_all(&(bytes.len() as u32).to_be_bytes())
                        .is_err()
                        || socket.write_all(&bytes).is_err()
                    {
                        break;
                    }
                }
            }
        });
        Self {
            port,
            published,
            calls,
            stop,
            worker: Some(worker),
        }
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.worker.take().unwrap().join().unwrap();
    }
}

struct Peer {
    child: Child,
    messages: mpsc::Receiver<Value>,
    _root: tempfile::TempDir,
}

impl Peer {
    fn send(&mut self, value: Value) {
        writeln!(self.child.stdin.as_mut().unwrap(), "{value}").unwrap();
        self.child.stdin.as_mut().unwrap().flush().unwrap();
    }

    fn receive(&self, matches: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let value = self
                .messages
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .unwrap();
            if matches(&value) {
                return value;
            }
        }
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn cli(port: u16, target: &str) -> Command {
    let mut cli = Command::new(env!("CARGO_BIN_EXE_unity-cli"));
    cli.args([
        "--host",
        "127.0.0.1",
        "--port",
        &port.to_string(),
        "--target",
        target,
        "--timeout-ms",
        "500",
    ])
    .env("UNITY_CLI_NO_AUTO_UPDATE", "1")
    .env_remove("UNITY_CLI_AUTH_TOKEN_FILE");
    cli
}

fn connect_mcp(mut cli: Command) -> Peer {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("disable-daemon"), "file").unwrap();
    let mut child = cli
        .arg("mcp")
        .env("UNITY_CLI_TOOLS_ROOT", root.path().join("disable-daemon"))
        .env("UNITY_CLI_EDITORS_DIR", root.path().join("editors"))
        .env_remove("UNITY_CLI_AUTH_TOKEN_FILE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            if send
                .send(serde_json::from_str(&line.unwrap()).unwrap())
                .is_err()
            {
                break;
            }
        }
    });
    let mut peer = Peer {
        child,
        messages: receive,
        _root: root,
    };
    peer.send(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}));
    peer.receive(|v| v["id"] == 1);
    peer.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    peer
}

#[test]
fn custom_catalog_calls_and_live_removal_share_cli_discovery_and_validation() {
    let editor = Editor::new();
    let output = cli(editor.port, "editor")
        .args(["--output", "json", "tool", "list"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let output: Value = serde_json::from_slice(&output.stdout).unwrap();
    let editor_tools = output["data"].as_array().unwrap();
    let mut expected: Vec<_> = include_str!(
        "../UnityCliBridge/Packages/unity-cli-bridge/Editor/Tools/BuiltinToolNames.cs"
    )
    .lines()
    .filter_map(|line| line.trim().strip_prefix('"')?.strip_suffix("\","))
    .collect();
    expected.push("mcp_probe_444");
    assert_eq!(
        editor_tools
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect::<Vec<_>>(),
        expected
    );
    assert!(editor_tools.iter().all(|tool| tool.get("target").is_none()));
    let mut peer = connect_mcp(cli(editor.port, "editor"));
    peer.send(json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}));
    let listed = peer.receive(|v| v["id"] == 2);
    let custom = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "mcp_probe_444")
        .expect("project tool must be exposed");
    assert_eq!(custom["inputSchema"]["required"], json!(["name"]));
    let tools = listed["result"]["tools"].as_array().unwrap();
    assert!(tools.iter().any(|tool| tool["name"] == "eval_csharp"));
    assert!(tools.iter().all(|tool| !matches!(
        tool["name"].as_str(),
        Some("get_logs" | "quit_player" | "take_screenshot")
    )));
    peer.send(json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"mcp_probe_444","arguments":{"name":"Sun"}}}));
    let result = peer.receive(|v| v["id"] == 3);
    assert_eq!(result["result"]["isError"], false);
    peer.send(json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"mcp_probe_444","arguments":{"name":5}}}));
    let result = peer.receive(|v| v["id"] == 4);
    assert_eq!(result["result"]["isError"], true);
    let envelope: Value =
        serde_json::from_str(result["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(envelope["errors"][0]["code"], "INVALID_ARGUMENT");
    assert_eq!(editor.calls.load(Ordering::SeqCst), 1);
    // The Editor stays connected; only its custom registry changes.
    while peer.messages.try_recv().is_ok() {}
    editor.published.store(false, Ordering::SeqCst);
    peer.receive(|v| v["method"] == "notifications/tools/list_changed");
    peer.send(json!({"jsonrpc":"2.0","id":5,"method":"tools/list"}));
    let result = peer.receive(|v| v["id"] == 5);
    assert!(!result["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v["name"] == "mcp_probe_444"));
}

#[test]
fn player_cli_and_mcp_publish_the_same_runtime_builtins() {
    let builtins = [
        "clear_logs",
        "find_gameobject",
        "get_component_values",
        "get_gameobject_details",
        "get_hierarchy",
        "get_logs",
        "list_tools",
        "ping",
        "quit_player",
        "take_screenshot",
    ];
    let descriptors: Vec<_> = builtins.iter().map(|name| {
        let properties = match *name {
            "take_screenshot" => json!({"superSize":{"type":"integer"}}),
            "get_logs" => json!({"count":{"type":"integer"},"type":{"type":"string"},"includeStackTrace":{"type":"boolean"}}),
            _ => json!({}),
        };
        json!({
            "name": name, "description": format!("Player descriptor for {name}"),
            "mutating": matches!(*name, "clear_logs" | "quit_player"),
            "executor":"remote", "source":"builtin", "response_schema":{},
            "params_schema":{"type":"object","properties":properties,"required":[],"additionalProperties":false}
        })
    }).collect();
    let player = Editor::with_catalog(Some(json!(descriptors)));
    let output = cli(player.port, "player")
        .args(["--output", "json", "tool", "list"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let output: Value = serde_json::from_slice(&output.stdout).unwrap();
    let listed = output["data"].as_array().unwrap();
    assert_eq!(listed.len(), builtins.len());
    let filtered = cli(player.port, "player")
        .args([
            "--output",
            "json",
            "tool",
            "list",
            "--query",
            "screenshot",
            "--category",
            "screenshots-video",
            "--names-only",
        ])
        .output()
        .unwrap();
    assert!(filtered.status.success());
    let filtered: Value = serde_json::from_slice(&filtered.stdout).unwrap();
    assert_eq!(filtered["data"], json!(["take_screenshot"]));
    let mut peer = connect_mcp(cli(player.port, "player"));
    peer.send(json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}));
    let response = peer.receive(|v| v["id"] == 2);
    let tools = response["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), builtins.len());
    for ((cli_tool, mcp_tool), descriptor) in listed.iter().zip(tools).zip(descriptors) {
        assert_eq!(cli_tool["target"], "player");
        assert_eq!(cli_tool["name"], descriptor["name"]);
        assert_eq!(cli_tool["params_schema"], descriptor["params_schema"]);
        assert_eq!(mcp_tool["name"], descriptor["name"]);
        assert_eq!(mcp_tool["description"], cli_tool["description"]);
        assert_eq!(mcp_tool["inputSchema"], cli_tool["params_schema"]);
        assert_eq!(
            mcp_tool["annotations"]["readOnlyHint"],
            cli_tool["mutating"] == false
        );
    }
    peer.send(json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"get_logs","arguments":{"count":1}}}));
    assert_eq!(peer.receive(|v| v["id"] == 3)["result"]["isError"], false);
    peer.send(
        json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"quit_editor"}}),
    );
    assert_eq!(peer.receive(|v| v["id"] == 4)["result"]["isError"], true);
}

#[test]
fn mcp_player_target_does_not_publish_editor_tools_at_an_editor_address() {
    let editor = Editor::new();
    let mut peer = connect_mcp(cli(editor.port, "player"));
    peer.send(json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}));
    assert_eq!(peer.receive(|v| v["id"] == 2)["result"]["tools"], json!([]));
    let output = cli(editor.port, "player")
        .args(["--output", "json", "system", "ping"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(response["errors"][0]["message"]
        .as_str()
        .unwrap()
        .contains("endpointKind=player"));
}
