use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::time::Instant;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

use crate::config::RuntimeConfig;
use crate::core::command_stats::TransportTiming;

const MAX_FRAME_BYTES: i32 = 10 * 1024 * 1024;

/// Unity accepted the request but did not start answering in time.
pub const RESPONSE_TIMEOUT_MESSAGE: &str = "Timed out while waiting for Unity response header";
/// Unity started answering but did not finish in time.
pub const PAYLOAD_TIMEOUT_MESSAGE: &str = "Timed out while reading Unity response payload";

pub struct UnityClient {
    stream: TcpStream,
    timeout: std::time::Duration,
    next_id: u64,
    auth_token: Option<String>,
    token_file: Option<super::auth::TokenFile>,
}

pub struct ToolCallResult {
    pub value: Value,
    pub timing: TransportTiming,
}

pub use crate::core::failure::UnityCommandError;

impl UnityClient {
    pub(crate) fn for_device(
        stream: TcpStream,
        timeout: std::time::Duration,
        token: String,
    ) -> Self {
        Self {
            stream,
            timeout,
            next_id: 1,
            auth_token: Some(token),
            token_file: None,
        }
    }

    pub(crate) fn set_timeout(&mut self, timeout: std::time::Duration) {
        self.timeout = timeout;
    }

    /// Reports whether the peer has already closed or reset this idle connection.
    ///
    /// Uses a non-blocking `MSG_PEEK` so nothing is consumed and nothing is sent;
    /// a pooled connection that fails this check can be replaced without any risk
    /// of delivering a request twice. Unexpected unread bytes also mark the
    /// connection unusable, because they would desynchronize response framing.
    pub(crate) fn is_peer_closed(&self) -> bool {
        let mut probe = [std::mem::MaybeUninit::<u8>::uninit(); 1];
        match socket2::SockRef::from(&self.stream).peek(&mut probe) {
            Err(error) => error.kind() != std::io::ErrorKind::WouldBlock,
            Ok(_) => true,
        }
    }

    pub async fn connect(config: &RuntimeConfig) -> Result<Self> {
        let started = Instant::now();
        let explicit_token_file =
            std::env::var_os("UNITY_CLI_AUTH_TOKEN_FILE").map(std::path::PathBuf::from);
        let mut waited_for_token = false;
        let (auth_token, token_file) = if let Some(path) = explicit_token_file {
            loop {
                match super::auth::read_token(&path) {
                    Ok(token) => break (token, Some(super::auth::TokenFile::Explicit(path))),
                    Err(error)
                        if error
                            .downcast_ref::<std::io::Error>()
                            .is_some_and(|error| error.kind() == std::io::ErrorKind::NotFound)
                            && started.elapsed() < config.timeout =>
                    {
                        waited_for_token = true;
                        // A reload/heartbeat can briefly replace this private file.
                        // No request has been sent; never fall back to another token.
                        tokio::time::sleep(
                            std::time::Duration::from_millis(25)
                                .min(config.timeout.saturating_sub(started.elapsed())),
                        )
                        .await;
                    }
                    Err(error) => return Err(error),
                }
            }
        } else {
            super::auth::discover_token(config)?
        };
        let connect_timeout = if waited_for_token {
            config.timeout.saturating_sub(started.elapsed())
        } else {
            config.timeout
        };
        let stream = timeout(
            connect_timeout,
            TcpStream::connect((config.host.as_str(), config.port)),
        )
        .await
        .with_context(|| {
            format!(
                "Connection timeout while connecting to Unity at {}:{}",
                config.host, config.port
            )
        })
        .and_then(|result| result.map_err(anyhow::Error::from))
        .context(crate::core::failure::FailureKind::Unreachable)?;

        Ok(Self {
            stream,
            timeout: config.timeout,
            next_id: 1,
            auth_token,
            token_file,
        })
    }

    async fn reconnect_if_rotated(&mut self) -> Result<bool> {
        let Some(source) = &self.token_file else {
            return Ok(false);
        };
        // Keep the original authentication error if no replacement is available.
        let Ok(Some(token)) = source.reload() else {
            return Ok(false);
        };
        if self.auth_token.as_ref() == Some(&token) {
            return Ok(false);
        }
        let peer = self.stream.peer_addr()?;
        self.stream = timeout(self.timeout, TcpStream::connect(peer))
            .await
            .context("Connection timeout while reconnecting to Unity")?
            .context(crate::core::failure::FailureKind::Unreachable)?;
        self.auth_token = Some(token);
        Ok(true)
    }

    pub async fn call_tool(&mut self, tool_name: &str, params: Value) -> Result<Value> {
        Ok(self.call_tool_with_timing(tool_name, params).await?.value)
    }

    pub async fn call_tool_with_timing(
        &mut self,
        tool_name: &str,
        params: Value,
    ) -> Result<ToolCallResult> {
        if !params.is_object() {
            bail!("Tool parameters must be a JSON object");
        }

        let total_started_at = Instant::now();
        let mut request = json!({
          "type": tool_name,
          "params": params,
        });
        let mut retried = false;
        let (mut send_ms, mut read_ms) = (0.0, 0.0);
        let response = loop {
            request["id"] = Value::String(self.next_id.to_string());
            if let Some(token) = &self.auth_token {
                request["authToken"] = Value::String(token.clone());
            }
            self.next_id += 1;

            let send_started_at = Instant::now();
            self.send_framed(&request)
                .await
                .context(crate::core::failure::FailureKind::Operation)?;
            send_ms += send_started_at.elapsed().as_secs_f64() * 1000.0;

            let read_started_at = Instant::now();
            let response = self
                .read_response()
                .await
                .context(crate::core::failure::FailureKind::Operation)?;
            read_ms += read_started_at.elapsed().as_secs_f64() * 1000.0;

            // The Bridge rejects authentication before dispatch. Never replay a
            // nested tool failure or a request whose delivery is uncertain.
            if !retried
                && response["code"] == "UNAUTHORIZED"
                && is_error_response(&response)
                && self.reconnect_if_rotated().await?
            {
                retried = true;
                continue;
            }
            break response;
        };

        let normalize_started_at = Instant::now();
        let bridge_version = response
            .pointer("/editorState/version")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let mut value = normalize_response(response)?;
        crate::core::failure::check_response(&value)?;
        // Bridges older than the ping `bridgeVersion` field still report their
        // package version in the envelope; surface it for version checks.
        if tool_name == "ping" {
            if let (Some(object), Some(version)) = (value.as_object_mut(), bridge_version) {
                object
                    .entry("bridgeVersion")
                    .or_insert(Value::String(version));
            }
        }
        let normalize_ms = normalize_started_at.elapsed().as_secs_f64() * 1000.0;

        Ok(ToolCallResult {
            value,
            timing: TransportTiming {
                send_ms,
                read_ms,
                normalize_ms,
                total_ms: total_started_at.elapsed().as_secs_f64() * 1000.0,
            },
        })
    }

    async fn send_framed(&mut self, request: &Value) -> Result<()> {
        let payload = serde_json::to_vec(request)?;
        let payload_len = i32::try_from(payload.len()).context("Request payload too large")?;

        let mut frame = Vec::with_capacity(4 + payload.len());
        frame.extend_from_slice(&payload_len.to_be_bytes());
        frame.extend_from_slice(&payload);

        timeout(self.timeout, self.stream.write_all(&frame))
            .await
            .context("Timed out while sending command to Unity")??;
        Ok(())
    }

    async fn read_response(&mut self) -> Result<Value> {
        let mut header = [0_u8; 4];
        timeout(self.timeout, self.stream.read_exact(&mut header))
            .await
            .context(RESPONSE_TIMEOUT_MESSAGE)??;

        let expected_len = i32::from_be_bytes(header);
        if (1..=MAX_FRAME_BYTES).contains(&expected_len) {
            let mut payload = vec![0_u8; expected_len as usize];
            timeout(self.timeout, self.stream.read_exact(&mut payload))
                .await
                .context(PAYLOAD_TIMEOUT_MESSAGE)??;
            return parse_json(&payload);
        }

        // Fallback for unframed JSON responses seen in tests/debug outputs.
        let mut buffer = header.to_vec();
        let mut chunk = [0_u8; 1024];

        for _ in 0..20 {
            if let Ok(value) = parse_json(&buffer) {
                return Ok(value);
            }

            match timeout(
                std::time::Duration::from_millis(250),
                self.stream.read(&mut chunk),
            )
            .await
            {
                Ok(Ok(0)) => break,
                Ok(Ok(read)) => {
                    buffer.extend_from_slice(&chunk[..read]);
                    if buffer.len() > MAX_FRAME_BYTES as usize {
                        bail!("Unframed response exceeded max size");
                    }
                }
                Ok(Err(err)) => return Err(err.into()),
                Err(_) => {
                    if let Ok(value) = parse_json(&buffer) {
                        return Ok(value);
                    }
                }
            }
        }

        parse_json(&buffer)
    }
}

fn parse_json(bytes: &[u8]) -> Result<Value> {
    let text = std::str::from_utf8(bytes).context("Unity response was not valid UTF-8")?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(anyhow!("Unity response was empty"));
    }
    serde_json::from_str(trimmed).context("Unity response was not valid JSON")
}

fn is_error_response(response: &Value) -> bool {
    response["error"].is_string()
        || response["status"]
            .as_str()
            .is_some_and(|s| s.eq_ignore_ascii_case("error"))
        || response["success"] == false
}

fn normalize_response(response: Value) -> Result<Value> {
    if is_error_response(&response) {
        return Err(UnityCommandError::new(response).into());
    }

    if let Some(payload) = response.get("result").or_else(|| response.get("data")) {
        let mut value = parse_embedded_json(payload.clone());
        if let (Some(object), Some(warnings)) = (
            value.as_object_mut(),
            response.get("warnings").and_then(Value::as_array),
        ) {
            let entry = object.entry("warnings").or_insert_with(|| json!([]));
            if let Some(existing) = entry.as_array_mut() {
                for warning in warnings {
                    if !existing.contains(warning) {
                        existing.push(warning.clone());
                    }
                }
            }
        }
        return Ok(value);
    }

    Ok(response)
}

fn parse_embedded_json(value: Value) -> Value {
    match value {
        Value::String(text) => serde_json::from_str::<Value>(&text).unwrap_or(Value::String(text)),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        normalize_response, parse_embedded_json, parse_json, UnityClient, UnityCommandError,
    };
    use crate::config::RuntimeConfig;
    use serde_json::{json, Value};
    use std::time::Duration;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use tokio::task::JoinHandle;

    #[test]
    fn reload_retries_only_the_rejected_compile_read_and_keeps_the_new_token() {
        let lock = crate::test_env::env_lock()
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let _environment = crate::test_env::TestEnvironment::new(&lock);
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let directory = crate::core::editor_discovery::editors_dir().unwrap();
            std::fs::create_dir_all(&directory).unwrap();
            let publish = move |token: &str| {
                std::fs::write(directory.join("editor.json"), json!({
                    "pid": std::process::id(), "projectPath": "/test", "host": "127.0.0.1",
                    "port": port, "heartbeatAt": std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64(),
                    "authToken": token
                }).to_string()).unwrap();
            };
            publish("old");
            let server = tokio::spawn(async move {
                let (mut socket, _) = listener.accept().await.unwrap();
                respond(&mut socket, |req| {
                    assert_eq!(req["type"], "refresh_assets");
                    json!({"status":"success","result":{}})
                }).await;
                respond(&mut socket, |req| {
                    assert_eq!(req["authToken"], "old");
                    assert_eq!(req["type"], "get_compilation_state");
                    publish("new");
                    json!({"status":"error","code":"UNAUTHORIZED","error":"Missing or invalid authentication token"})
                }).await;
                drop(socket);
                let (mut socket, _) = listener.accept().await.unwrap();
                for id in ["3", "4"] {
                    respond(&mut socket, |req| {
                        assert_eq!(req["id"], id);
                        assert_eq!(req["authToken"], "new");
                        assert_eq!(req["type"], "get_compilation_state");
                        assert_eq!(req["params"], json!({"includeMessages":true}));
                        json!({"status":"success","result":{"isCompiling":false}})
                    }).await;
                }
            });
            let mut client = UnityClient::connect(&RuntimeConfig {
                host: "127.0.0.1".into(), port, timeout: Duration::from_secs(2),
            }).await.unwrap();
            client.call_tool("refresh_assets", json!({})).await.unwrap();
            for _ in 0..2 {
                let state = client.call_tool("get_compilation_state", json!({"includeMessages":true})).await.unwrap();
                assert_eq!(state["isCompiling"], false);
            }
            server.await.unwrap();
        });
    }

    #[test]
    fn explicit_file_retries_at_most_once_and_preserves_the_last_rejection() {
        let lock = crate::test_env::env_lock()
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let _environment = crate::test_env::TestEnvironment::new(&lock);
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join("editor.json");
            std::env::set_var("UNITY_CLI_AUTH_TOKEN_FILE", &file);
            let publish = move |token| {
                std::fs::write(&file, json!({"authToken": token}).to_string()).unwrap();
            };
            publish("first");
            let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
            let mut client = UnityClient::connect(&RuntimeConfig {
                host: "127.0.0.1".into(),
                port: listener.local_addr().unwrap().port(),
                timeout: Duration::from_secs(2),
            })
            .await
            .unwrap();
            std::env::remove_var("UNITY_CLI_AUTH_TOKEN_FILE");
            let server = tokio::spawn(async move {
                for (current, next) in [("first", "second"), ("second", "third")] {
                    let (mut socket, _) = listener.accept().await.unwrap();
                    respond(&mut socket, |req| {
                        assert_eq!(req["authToken"], current);
                        publish(next);
                        json!({"status":"error","code":"UNAUTHORIZED","id":req["id"]})
                    })
                    .await;
                }
            });
            let error = client.call_tool("ping", json!({})).await.unwrap_err();
            let failure = error.downcast_ref::<UnityCommandError>().unwrap();
            assert_eq!(failure.response["code"], "UNAUTHORIZED");
            assert_eq!(failure.response["id"], "2");
            server.await.unwrap();
        });
    }

    #[test]
    fn every_request_carries_token_from_private_lockfile() {
        let lock = crate::test_env::env_lock()
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let _environment = crate::test_env::TestEnvironment::new(&lock);
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let token = "test-instance-token-do-not-log";
            let (port, server) = spawn_mock_server(move |request| {
                assert_eq!(request["authToken"], token);
                json!({"status": "success", "result": {"ok": true}})
            })
            .await;
            let directory = crate::core::editor_discovery::editors_dir().unwrap();
            std::fs::create_dir_all(&directory).unwrap();
            std::fs::write(
                directory.join("editor.json"),
                json!({
                    "pid": std::process::id(), "projectPath": "/test", "host": "127.0.0.1",
                    "port": port, "heartbeatAt": std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64(),
                    "authToken": token
                })
                .to_string(),
            )
            .unwrap();
            let mut client = UnityClient::connect(&RuntimeConfig {
                host: "127.0.0.1".into(),
                port,
                timeout: Duration::from_secs(2),
            })
            .await
            .unwrap();
            let result = client.call_tool("ping", json!({})).await;
            server.await.unwrap();
            assert!(result.is_ok());
        });
    }

    #[test]
    fn connect_waits_for_the_same_private_token_file_before_sending_a_request() {
        let lock = crate::test_env::env_lock()
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let _environment = crate::test_env::TestEnvironment::new(&lock);
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let token = "reloaded-private-token-do-not-log";
            let directory = tempfile::tempdir().unwrap();
            let file = directory.path().join("editor.json");
            let other_file = directory.path().join("other-editor.json");
            std::env::set_var("UNITY_CLI_AUTH_TOKEN_FILE", &file);
            let (port, server) = spawn_mock_server(move |request| {
                assert_eq!(request["authToken"], token);
                json!({"status":"success","result":{"ok":true}})
            })
            .await;
            let publish = tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(50)).await;
                std::fs::write(
                    &other_file,
                    json!({"authToken":"other-editor-token"}).to_string(),
                )
                .unwrap();
                std::env::set_var("UNITY_CLI_AUTH_TOKEN_FILE", other_file);
                std::fs::write(file, json!({"authToken":token}).to_string()).unwrap();
            });
            let config = RuntimeConfig {
                host: "127.0.0.1".into(),
                port,
                timeout: Duration::from_secs(2),
            };
            let mut client = UnityClient::connect(&config).await.unwrap();
            assert!(client.call_tool("ping", json!({})).await.unwrap()["ok"]
                .as_bool()
                .unwrap());
            publish.await.unwrap();
            server.await.unwrap();
        });
    }

    #[test]
    fn missing_private_token_file_is_bounded_and_never_sends_an_unauthenticated_request() {
        let lock = crate::test_env::env_lock()
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let _environment = crate::test_env::TestEnvironment::new(&lock);
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let directory = tempfile::tempdir().unwrap();
            std::env::set_var(
                "UNITY_CLI_AUTH_TOKEN_FILE",
                directory.path().join("missing.json"),
            );
            let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
            let config = RuntimeConfig {
                host: "127.0.0.1".into(),
                port: listener.local_addr().unwrap().port(),
                timeout: Duration::from_millis(50),
            };
            let started = std::time::Instant::now();
            let outcome =
                tokio::time::timeout(Duration::from_secs(2), UnityClient::connect(&config))
                    .await
                    .expect("credential wait must be bounded");
            let error = outcome.err().expect("missing credentials must fail");
            assert!(started.elapsed() >= config.timeout);
            assert!(format!("{error:#}").contains("Unable to read Editor authentication file"));
            assert!(
                tokio::time::timeout(Duration::from_millis(10), listener.accept())
                    .await
                    .is_err()
            );
        });
    }

    #[test]
    fn normalize_failure_preserves_complete_error_envelope() {
        for response in [
            json!({"id": "7", "status": "error", "error": "Build failed", "code": "BUILD_FAILED",
                "details": {"buildId": "build-123", "state": "failed", "reportResult": "Failed",
                    "errors": ["Compiler error"], "totalErrors": 1, "artifacts": []}}),
            json!({"success": false, "code": "BUILD_INTERRUPTED",
                "details": {"buildId": "build-456", "state": "interrupted"}}),
        ] {
            let error =
                normalize_response(response.clone()).expect_err("failure must remain an error");
            let failure = error
                .downcast_ref::<UnityCommandError>()
                .expect("structured Unity error");
            assert_eq!(failure.response, response);
            assert!(error
                .to_string()
                .contains(response["code"].as_str().unwrap()));
        }
    }

    async fn spawn_mock_server<F>(handler: F) -> (u16, JoinHandle<()>)
    where
        F: FnOnce(Value) -> Value + Send + 'static,
    {
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .expect("listener bind must succeed");
        let port = listener
            .local_addr()
            .expect("listener should have local addr")
            .port();

        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.expect("accept must succeed");
            respond(&mut socket, handler).await;
        });

        (port, server)
    }

    async fn respond(socket: &mut tokio::net::TcpStream, handler: impl FnOnce(Value) -> Value) {
        let mut len_buf = [0_u8; 4];
        socket
            .read_exact(&mut len_buf)
            .await
            .expect("request header must be readable");
        let payload_len = i32::from_be_bytes(len_buf);
        let mut payload = vec![0_u8; payload_len as usize];
        socket
            .read_exact(&mut payload)
            .await
            .expect("request payload must be readable");

        let request: Value =
            serde_json::from_slice(&payload).expect("request payload must be valid JSON");
        let response = handler(request);
        let response_bytes =
            serde_json::to_vec(&response).expect("response serialization must succeed");
        let mut frame = Vec::with_capacity(4 + response_bytes.len());
        frame.extend_from_slice(&(response_bytes.len() as i32).to_be_bytes());
        frame.extend_from_slice(&response_bytes);
        socket
            .write_all(&frame)
            .await
            .expect("response frame write must succeed");
    }

    #[tokio::test]
    async fn call_tool_returns_result_on_success() {
        let (port, server) = spawn_mock_server(|request| {
            assert_eq!(request["type"], "ping");
            assert_eq!(request["params"]["message"], "hello");
            json!({
                "id": request["id"],
                "status": "success",
                "result": { "ok": true, "echo": "hello" }
            })
        })
        .await;

        let config = RuntimeConfig {
            host: "127.0.0.1".to_string(),
            port,
            timeout: Duration::from_millis(500),
        };
        let mut client = UnityClient::connect(&config)
            .await
            .expect("client should connect");
        let result = client
            .call_tool("ping", json!({ "message": "hello" }))
            .await
            .expect("tool call should succeed");

        assert_eq!(result["ok"], true);
        assert_eq!(result["echo"], "hello");
        server.await.expect("server task should complete");
    }

    #[tokio::test]
    async fn ping_backfills_bridge_version_from_editor_state_envelope() {
        let (port, server) = spawn_mock_server(|request| {
            json!({
                "id": request["id"],
                "status": "success",
                "result": { "message": "pong" },
                "editorState": { "version": "0.15.3" }
            })
        })
        .await;

        let config = RuntimeConfig {
            host: "127.0.0.1".to_string(),
            port,
            timeout: Duration::from_millis(500),
        };
        let mut client = UnityClient::connect(&config)
            .await
            .expect("client should connect");
        let result = client
            .call_tool("ping", json!({}))
            .await
            .expect("ping should succeed");

        assert_eq!(result["bridgeVersion"], "0.15.3");
        server.await.expect("server task should complete");
    }

    #[tokio::test]
    async fn call_tool_with_timing_reports_non_negative_durations() {
        let (port, server) = spawn_mock_server(|request| {
            json!({
                "id": request["id"],
                "status": "success",
                "result": { "ok": true }
            })
        })
        .await;

        let config = RuntimeConfig {
            host: "127.0.0.1".to_string(),
            port,
            timeout: Duration::from_millis(500),
        };
        let mut client = UnityClient::connect(&config)
            .await
            .expect("client should connect");
        let result = client
            .call_tool_with_timing("ping", json!({}))
            .await
            .expect("tool call should succeed");

        assert_eq!(result.value["ok"], true);
        assert!(result.timing.total_ms >= 0.0);
        assert!(result.timing.send_ms >= 0.0);
        assert!(result.timing.read_ms >= 0.0);
        assert!(result.timing.normalize_ms >= 0.0);
        server.await.expect("server task should complete");
    }

    #[tokio::test]
    async fn call_tool_returns_error_on_failure_response() {
        let (port, server) = spawn_mock_server(|request| {
            json!({
                "id": request["id"],
                "status": "error",
                "error": "boom",
                "code": "E_FAIL"
            })
        })
        .await;

        let config = RuntimeConfig {
            host: "127.0.0.1".to_string(),
            port,
            timeout: Duration::from_millis(500),
        };
        let mut client = UnityClient::connect(&config)
            .await
            .expect("client should connect");
        let error = client
            .call_tool("ping", json!({}))
            .await
            .expect_err("tool call must fail");
        let msg = format!("{error:#}");

        assert!(msg.contains("boom"));
        assert!(msg.contains("E_FAIL"));
        server.await.expect("server task should complete");
    }

    #[test]
    fn parse_json_rejects_empty_and_non_utf8_payload() {
        let empty = parse_json(b"   ").expect_err("empty payload should be rejected");
        assert!(empty.to_string().contains("empty"));

        let invalid_utf8 =
            parse_json(&[0xFF, 0xFE, 0xFD]).expect_err("invalid UTF-8 should be rejected");
        assert!(invalid_utf8.to_string().contains("UTF-8"));
    }

    #[test]
    fn parse_json_accepts_trimmed_json() {
        let parsed = parse_json(b"  {\"ok\":true}  ").expect("valid JSON should parse");
        assert_eq!(parsed["ok"], true);
    }

    #[test]
    fn normalize_response_handles_success_and_error_shapes() {
        let result = normalize_response(json!({
            "status": "success",
            "result": "{\"count\":2}"
        }))
        .expect("success response should parse embedded JSON");
        assert_eq!(result["count"], 2);

        let from_data = normalize_response(json!({
            "success": true,
            "data": { "ok": true }
        }))
        .expect("data response should pass");
        assert_eq!(from_data["ok"], true);

        let status_error = normalize_response(json!({
            "status": "error",
            "code": "E_FAIL"
        }))
        .expect_err("status=error should fail");
        assert!(status_error.to_string().contains("status=error"));

        let explicit_error = normalize_response(json!({
            "error": "boom",
            "code": "E_BANG"
        }))
        .expect_err("explicit error should fail");
        assert!(explicit_error.to_string().contains("boom"));
        assert!(explicit_error.to_string().contains("E_BANG"));

        let success_false = normalize_response(json!({
            "success": false,
            "code": "E_DOWN"
        }))
        .expect_err("success=false should fail");
        assert!(success_false.to_string().contains("E_DOWN"));
    }

    #[test]
    fn parse_embedded_json_keeps_plain_strings() {
        assert_eq!(
            parse_embedded_json(json!("{\"value\":1}")),
            json!({ "value": 1 })
        );
        assert_eq!(parse_embedded_json(json!("not-json")), json!("not-json"));
        assert_eq!(parse_embedded_json(json!({ "x": 1 })), json!({ "x": 1 }));
    }
}
