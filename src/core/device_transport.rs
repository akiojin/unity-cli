//! A short-lived in-process relay. Never expose a credential to a second
//! localhost client or leave the listener running after the operation.
use super::{
    device::{self, DeviceTargetError, Reason},
    usbmux,
};
use crate::transport::UnityClient;
use anyhow::{bail, ensure, Context, Result};
use serde_json::json;
use std::{io::ErrorKind, net::Ipv4Addr, time::Duration};
use tokio::net::{TcpListener, TcpStream};

#[derive(Clone, Debug, PartialEq)]
pub struct Selection {
    serial: String,
    build: device::Metadata,
    credential_digest: [u8; 32],
}

pub struct Connection {
    pub client: UnityClient,
    _forward: Option<TemporaryForward>,
    relay: Option<(tokio::task::JoinHandle<()>, TcpListener)>,
}

struct TemporaryForward {
    adb: super::adb::Adb,
    serial: String,
    local: u16,
    remote: u16,
}

impl Drop for TemporaryForward {
    fn drop(&mut self) {
        // remove checks the full mapping again before deleting it.
        if self
            .adb
            .remove(&self.serial, self.local, self.remote)
            .is_err()
        {
            tracing::warn!("Could not clean up the temporary Android USB forward");
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        if let Some((task, _)) = &self.relay {
            task.abort()
        }
    }
}

async fn relay(remote: usbmux::Stream, token: &str, timeout: Duration) -> Result<Connection> {
    remote.set_nonblocking(true)?;
    #[cfg(unix)]
    let mut remote = tokio::net::UnixStream::from_std(remote)?;
    #[cfg(windows)]
    let mut remote = TcpStream::from_std(remote)?;
    let mut available = None;
    for port in 16400..=u16::MAX {
        match TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await {
            Ok(l) => {
                available = Some(l);
                break;
            }
            Err(e) if e.kind() == ErrorKind::AddrInUse => continue,
            Err(e) => return Err(e.into()),
        }
    }
    let Some(listener) = available else {
        bail!("No free device relay port")
    };
    let stream = TcpStream::connect(listener.local_addr()?).await?;
    let (mut peer, addr) = listener.accept().await?;
    ensure!(
        addr == stream.local_addr()?,
        "Unexpected connection to device relay"
    );
    let relay = tokio::spawn(async move {
        let _ = tokio::io::copy_bidirectional(&mut peer, &mut remote).await;
    });
    Ok(Connection {
        client: UnityClient::for_device(stream, timeout, token.to_owned()),
        _forward: None,
        relay: Some((relay, listener)),
    })
}

fn failure(entry: &mut device::Entry, reason: Reason) -> anyhow::Error {
    entry.observe(reason);
    let code = match reason {
        Reason::Timeout => "DEVICE_UNRESPONSIVE",
        Reason::Refused => "DEVICE_NOT_RUNNING",
        Reason::Unauthorized => "UNAUTHORIZED",
        Reason::Disconnected => "DEVICE_NOT_FOUND",
        _ => "DEVICE_UNREACHABLE",
    };
    DeviceTargetError::new(code, reason.guidance()).into()
}

async fn probe<F>(
    entry: &mut device::Entry,
    token: &str,
    timeout: Duration,
    dial: F,
) -> Result<Connection>
where
    F: Fn(u16) -> Result<usbmux::Stream> + Clone + Send + 'static,
{
    let until = tokio::time::Instant::now() + timeout;
    for port in entry.build.configured_port..=6420 {
        let open = dial.clone();
        let remote =
            match tokio::time::timeout_at(until, tokio::task::spawn_blocking(move || open(port)))
                .await
            {
                Err(_) => return Err(failure(entry, Reason::Timeout)),
                Ok(job) => match job? {
                    Ok(s) => s,
                    Err(e) => match e.downcast_ref::<usbmux::ConnectError>() {
                        Some(usbmux::ConnectError(3)) => continue,
                        Some(usbmux::ConnectError(2)) => {
                            return Err(failure(entry, Reason::Disconnected))
                        }
                        _ if e.is::<usbmux::Unavailable>() => {
                            entry.observe(Reason::Transport);
                            return Err(e);
                        }
                        _ => return Err(failure(entry, Reason::Transport)),
                    },
                },
            };
        let mut conn = relay(remote, token, timeout).await?;
        entry.device_port = Some(port);
        entry.port = Some(
            conn.relay
                .as_ref()
                .context("Missing iOS relay")?
                .1
                .local_addr()?
                .port(),
        );
        match tokio::time::timeout_at(until, conn.client.call_tool("ping", json!({}))).await {
            Ok(Ok(reply)) if reply["endpointKind"] == "player" && reply["message"] == "pong" => {
                entry.observe(Reason::Pong);
                return Ok(conn);
            }
            Err(_) => return Err(failure(entry, Reason::Timeout)),
            Ok(Err(e)) if e.is::<tokio::time::error::Elapsed>() => {
                return Err(failure(entry, Reason::Timeout))
            }
            Ok(Err(e)) if crate::failure::classify(&e).code == "UNAUTHORIZED" => {
                return Err(failure(entry, Reason::Unauthorized))
            }
            _ => return Err(failure(entry, Reason::Transport)),
        }
    }
    Err(failure(entry, Reason::Refused))
}

async fn android_probe(
    entry: &mut device::Entry,
    adb: &super::adb::Adb,
    token: &str,
    timeout: Duration,
    explicit: Option<u16>,
) -> Result<Connection> {
    let serial = entry.serial.clone();
    let package = entry.build.package.clone();
    let until = tokio::time::Instant::now() + timeout;
    if !adb.running(&serial, &package)? {
        return Err(failure(entry, Reason::Refused));
    }
    let previous = entry.device_port;
    let configured = entry.build.configured_port;
    let automatic = previous
        .into_iter()
        .filter(|p| (6400..=6420).contains(p))
        .chain((configured..=6420).filter(|p| Some(*p) != previous));
    for remote in explicit
        .into_iter()
        .chain(automatic.filter(|_| explicit.is_none()))
    {
        if tokio::time::Instant::now() >= until {
            break;
        }
        let local = match (entry.port, entry.device_port) {
            (Some(local), Some(old)) if old == remote && adb.owns(&serial, local, remote)? => local,
            _ => adb.forward(&serial, remote)?,
        };
        entry.port = Some(local);
        entry.device_port = Some(remote);
        let forward = explicit.map(|_| TemporaryForward {
            adb: adb.clone(),
            serial: serial.clone(),
            local,
            remote,
        });
        let dial = async {
            let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, local)).await?;
            let mut client = UnityClient::for_device(stream, timeout, token.to_owned());
            let reply = client.call_tool("ping", json!({})).await?;
            ensure!(
                reply["endpointKind"] == "player" && reply["message"] == "pong",
                "Not a Player"
            );
            if explicit.is_some() {
                let version = reply["bridgeVersion"].as_str().unwrap_or_default();
                ensure!(
                    !version.is_empty()
                        && (entry.build.bridge_version.is_empty()
                            || version == entry.build.bridge_version),
                    "Unexpected Player bridge version"
                );
            }
            Ok::<_, anyhow::Error>(client)
        };
        match tokio::time::timeout_at(until, dial).await {
            Ok(Ok(client)) => {
                entry.observe(Reason::Pong);
                return Ok(Connection {
                    client,
                    _forward: forward,
                    relay: None,
                });
            }
            Ok(Err(e)) if crate::failure::classify(&e).code == "UNAUTHORIZED" => {
                entry.observe(Reason::Unauthorized);
                return Err(DeviceTargetError::new("UNAUTHORIZED", "Check the project, installed build and current Player startup log. Select the Android Player with --device-package ID --device-port PORT.").into());
            }
            Err(_) => return Err(failure(entry, Reason::Timeout)),
            Ok(Err(e)) if explicit.is_some() => {
                if e.is::<tokio::time::error::Elapsed>() || e.is::<std::io::Error>() {
                    return Err(failure(entry, Reason::Timeout));
                }
                return Err(DeviceTargetError::new("DEVICE_UNREACHABLE", "Expected a matching Android Player pong. Check the installed build and current device port.").into());
            }
            _ => {
                adb.remove(&serial, local, remote)?;
                entry.port = None;
                entry.device_port = None;
            }
        }
    }
    let reason = if adb.running(&serial, &package)? {
        Reason::Timeout
    } else {
        Reason::Refused
    };
    Err(failure(entry, reason))
}

pub async fn connect(cli: &crate::cli::Cli) -> Result<Connection> {
    crate::config::fail_if_legacy_env_set()?;
    let serial = cli.device.clone();
    let root = cli.project_path.clone();
    let package = cli.device_package.clone();
    let (target, build) = tokio::task::spawn_blocking(move || {
        device::resolve(serial.as_deref(), root.as_deref(), package.as_deref())
    })
    .await??;
    let mut entry = device::Entry::new(target.serial(), &build.metadata);
    let timeout = Duration::from_millis(
        cli.timeout_ms
            .unwrap_or_else(crate::config::default_timeout_ms),
    );
    if let (Some(port), device::Target::Android(adb, _)) = (cli.device_port, &target) {
        use sha2::{Digest, Sha256};
        let token = build.credential()?;
        let selected = Selection {
            serial: entry.serial.clone(),
            build: build.metadata.clone(),
            credential_digest: Sha256::digest(token.as_bytes()).into(),
        };
        ensure!(
            cli.device_selection.get_or_init(|| selected.clone()) == &selected,
            "Android device or build changed during the command"
        );
        return android_probe(&mut entry, adb, &token, timeout, Some(port)).await;
    }
    let dir = device::directory("devices")?;
    if let Some(old) = device::read_entries(&dir)?
        .into_iter()
        .find(|e| e.serial == entry.serial && e.build.platform == entry.build.platform)
    {
        if old.build == entry.build {
            entry.last_seen_at = old.last_seen_at;
        }
        if entry.build.platform == "android" {
            if old.build != entry.build && (old.port.is_some() || old.device_port.is_some()) {
                return Err(device::selection_conflict().into());
            }
            entry.port = old.port;
            entry.device_port = old.device_port;
        }
    }
    let token = build.credential()?;
    let result = match target {
        device::Target::Ios(phone) => {
            probe(&mut entry, &token, timeout, move |port| {
                usbmux::connect(&phone, port)
            })
            .await
        }
        device::Target::Android(adb, _) => {
            android_probe(&mut entry, &adb, &token, timeout, None).await
        }
    };
    entry.save(&dir)?;
    result
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    fn fixture() -> (usbmux::Phone, device::Entry) {
        let phone = usbmux::Phone {
            id: 42,
            serial: "A1".into(),
            pairing: usbmux::Pairing::Unknown,
        };
        let b=serde_json::from_value(json!({"package":"com.test","projectPath":"/game","builtAt":"now","configuredPort":6400})).unwrap();
        let e = device::Entry::new(&phone.serial, &b);
        (phone, e)
    }
    fn fake(port: u16) -> Result<usbmux::Stream> {
        if port != 6401 {
            return Err(usbmux::ConnectError(3).into());
        }
        let (s, mut peer) = usbmux::Stream::pair()?;
        std::thread::spawn(move || {
            let mut header = [0; 4];
            peer.read_exact(&mut header).unwrap();
            let mut raw = vec![0; u32::from_be_bytes(header) as usize];
            peer.read_exact(&mut raw).unwrap();
            let msg: serde_json::Value = serde_json::from_slice(&raw).unwrap();
            assert_eq!(msg["authToken"], "fixture");
            let reply=json!({"id":msg["id"],"status":"success","result":{"endpointKind":"player","message":"pong"}}).to_string();
            peer.write_all(&(reply.len() as u32).to_be_bytes()).unwrap();
            peer.write_all(reply.as_bytes()).unwrap();
        });
        Ok(s)
    }
    #[tokio::test]
    async fn separate_ports_and_fallback() {
        let (_, mut a) = fixture();
        let (_, mut b) = fixture();
        b.serial = "B2".into();
        let timeout = Duration::from_secs(2);
        let _first = probe(&mut a, "fixture", timeout, fake).await.unwrap();
        let _second = probe(&mut b, "fixture", timeout, fake).await.unwrap();
        assert_eq!(a.device_port, Some(6401));
        assert_ne!(a.port, b.port);
        assert!(a.port.unwrap() >= 16400);
        assert_eq!(a.state, device::State::Ready);
    }
    #[tokio::test]
    async fn connected_but_silent_is_unresponsive() {
        let (_, mut e) = fixture();
        let (s, _peer) = usbmux::Stream::pair().unwrap();
        let s = std::sync::Arc::new(s);
        let result = probe(&mut e, "fixture", Duration::from_millis(100), move |_| {
            Ok(s.try_clone()?)
        })
        .await;
        assert!(result.is_err());
        assert_eq!(e.state, device::State::Unresponsive);
    }
    #[tokio::test]
    async fn refused_and_disconnect_are_distinct() {
        let (_, mut e) = fixture();
        for (code, state) in [
            (3, device::State::NotRunning),
            (2, device::State::Unreachable),
        ] {
            assert!(
                probe(&mut e, "fixture", Duration::from_secs(1), move |_| Err(
                    usbmux::ConnectError(code).into()
                ))
                .await
                .is_err()
            );
            assert_eq!(e.state, state);
        }
    }
}
