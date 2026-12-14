//! USB-only usbmuxd v1 plist protocol. No pairing records are read.
use anyhow::{bail, Context, Result};
use plist::{Dictionary, Value};
use std::io::{Read, Write};
use std::time::Duration;
#[cfg(unix)]
pub type Stream = std::os::unix::net::UnixStream;
#[cfg(windows)]
pub type Stream = std::net::TcpStream;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Pairing {
    Paired,
    Unpaired,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct Phone {
    pub id: u32,
    pub serial: String,
    pub pairing: Pairing,
}

pub fn normalized(s: &str) -> String {
    s.replace('-', "").to_ascii_lowercase()
}

fn parse(list: &[Value], info: &serde_json::Value) -> Result<Vec<Phone>> {
    let mut phones = Vec::new();
    for entry in list {
        let d = entry.as_dictionary().context("Invalid usbmuxd device")?;
        let p = d
            .get("Properties")
            .and_then(Value::as_dictionary)
            .context("Missing device properties")?;
        if p.get("ConnectionType").and_then(Value::as_string) != Some("USB") {
            continue;
        }
        let serial = p
            .get("SerialNumber")
            .and_then(Value::as_string)
            .context("Missing UDID")?;
        if normalized(serial).is_empty()
            || serial.len() > 128
            || !serial
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            bail!("Invalid USB serial")
        }
        let id = d
            .get("DeviceID")
            .and_then(Value::as_unsigned_integer)
            .context("Missing device id")?
            .try_into()?;
        let state = info
            .pointer("/result/devices")
            .and_then(|v| v.as_array())
            .and_then(|items| {
                items.iter().find(|item| {
                    item.pointer("/hardwareProperties/udid")
                        .and_then(|v| v.as_str())
                        .is_some_and(|s| normalized(s) == normalized(serial))
                })
            })
            .and_then(|item| item.pointer("/connectionProperties/pairingState")?.as_str());
        let pairing = match state {
            Some("paired") => Pairing::Paired,
            Some("unpaired") => Pairing::Unpaired,
            _ => Pairing::Unknown,
        };
        phones.push(Phone {
            id,
            serial: serial.to_owned(),
            pairing,
        });
    }
    Ok(phones)
}

fn pairing_info() -> serde_json::Value {
    #[cfg(target_os = "macos")]
    if let Ok(out) = std::process::Command::new("/usr/bin/xcrun")
        .args([
            "devicectl",
            "list",
            "devices",
            "--timeout",
            "5",
            "--quiet",
            "--json-output",
            "/dev/stdout",
        ])
        .output()
    {
        if out.status.success() {
            return serde_json::from_slice(&out.stdout).unwrap_or_default();
        }
    }
    serde_json::Value::Null
}

#[derive(Debug, thiserror::Error)]
#[error("Cannot connect to usbmuxd. Check Apple Mobile Device Support on Windows or the local usbmuxd service.")]
pub struct Unavailable;

fn open() -> Result<Stream> {
    #[cfg(unix)]
    let s = Stream::connect("/var/run/usbmuxd");
    #[cfg(windows)]
    let s = Stream::connect_timeout(
        &std::net::SocketAddr::from(([127, 0, 0, 1], 27015)),
        Duration::from_secs(2),
    );
    let s = s.context(Unavailable)?;
    s.set_read_timeout(Some(Duration::from_secs(3)))?;
    s.set_write_timeout(Some(Duration::from_secs(3)))?;
    Ok(s)
}

fn read_reply(r: &mut impl Read) -> Result<Dictionary> {
    let mut h = [0; 16];
    r.read_exact(&mut h)?;
    let n = u32::from_le_bytes(h[..4].try_into().unwrap()) as usize;
    if !(17..=1048576).contains(&n) || h[4..] != [1, 0, 0, 0, 8, 0, 0, 0, 1, 0, 0, 0] {
        bail!("Invalid usbmuxd frame")
    }
    let mut payload = vec![0; n - 16];
    r.read_exact(&mut payload)?;
    Value::from_reader(std::io::Cursor::new(payload))?
        .into_dictionary()
        .context("Invalid usbmuxd reply")
}

fn request(s: &mut Stream, kind: &str, target: Option<(u32, u16)>) -> Result<Dictionary> {
    let mut d = Dictionary::new();
    d.insert("MessageType".into(), kind.into());
    d.insert("ProgName".into(), "unity-cli".into());
    d.insert(
        "ClientVersionString".into(),
        env!("CARGO_PKG_VERSION").into(),
    );
    d.insert("kLibUSBMuxVersion".into(), 3u64.into());
    if let Some((id, port)) = target {
        d.insert("DeviceID".into(), u64::from(id).into());
        d.insert("PortNumber".into(), u64::from(port.to_be()).into());
    }
    let mut body = Vec::new();
    Value::Dictionary(d).to_writer_xml(&mut body)?;
    let mut frame = Vec::with_capacity(body.len() + 16);
    for word in [body.len() as u32 + 16, 1, 8, 1] {
        frame.extend(word.to_le_bytes())
    }
    frame.extend(body);
    s.write_all(&frame)?;
    read_reply(s)
}

pub fn list() -> Result<Vec<Phone>> {
    #[cfg(all(test, unix))]
    if std::env::var_os("UNITY_CLI_TEST_FORWARD").is_some() {
        return Ok(vec![Phone {
            id: 595,
            serial: "TEST-595".into(),
            pairing: Pairing::Unknown,
        }]);
    }
    let d = request(&mut open()?, "ListDevices", None)?;
    let list = d
        .get("DeviceList")
        .and_then(Value::as_array)
        .context("Missing usbmuxd DeviceList")?;
    let info = if list.is_empty() {
        serde_json::Value::Null
    } else {
        pairing_info()
    };
    parse(list, &info)
}

#[derive(Debug, thiserror::Error)]
#[error("usbmuxd Connect returned {0}")]
pub struct ConnectError(pub u64);

pub fn connect(phone: &Phone, port: u16) -> Result<Stream> {
    #[cfg(all(test, unix))]
    if let Ok(local) = std::env::var("UNITY_CLI_TEST_FORWARD") {
        assert_eq!(phone.id, 595);
        if port != 6401 {
            return Err(ConnectError(3).into());
        }
        let (client, other) = Stream::pair()?;
        other.set_nonblocking(true)?;
        let addr = (std::net::Ipv4Addr::LOCALHOST, local.parse::<u16>()?);
        tokio::spawn(async move {
            let mut remote = tokio::net::TcpStream::connect(addr).await.unwrap();
            let mut peer = tokio::net::UnixStream::from_std(other).unwrap();
            let _ = tokio::io::copy_bidirectional(&mut peer, &mut remote).await;
        });
        return Ok(client);
    }
    if phone.pairing == Pairing::Unpaired {
        bail!("Unlock the iPhone and trust this computer")
    }
    let mut s = open()?;
    let reply = request(&mut s, "Connect", Some((phone.id, port)))?;
    let code = reply
        .get("Number")
        .and_then(Value::as_unsigned_integer)
        .context("Missing usbmuxd result")?;
    if code != 0 {
        return Err(ConnectError(code).into());
    }
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires the paired USB test phone"]
    fn paired_phone() {
        let phones = list().unwrap();
        let target = std::env::var("UNITY_CLI_DEVICE").unwrap();
        let phone = phones
            .iter()
            .find(|p| normalized(&p.serial) == normalized(&target))
            .expect("USB test device");
        assert_eq!(phone.pairing, Pairing::Paired);
        match connect(phone, 6400) {
            Ok(_) => println!("USB connected"),
            Err(e) => assert!(
                matches!(e.downcast_ref::<ConnectError>(), Some(ConnectError(3))),
                "{e}"
            ),
        }
    }
    #[test]
    fn recorded_device_list() {
        let xml = include_bytes!("../../tests/fixtures/usbmux-devices.plist");
        let reply = Value::from_reader_xml(&xml[..]).unwrap();
        let list = reply.as_dictionary().unwrap()["DeviceList"]
            .as_array()
            .unwrap();
        let phones = parse(list, &serde_json::Value::Null).unwrap();
        assert_eq!(phones[0].serial, "ABC-123");
    }
    #[test]
    fn absent_service_has_specific_failure() {
        assert_eq!(
            crate::failure::classify(&Unavailable.into()).code,
            "USBMUXD_UNAVAILABLE"
        );
    }
    #[test]
    fn usb_only_matched_pairing_and_disconnect() {
        let device = |id: u64, serial: &str, kind: &str| {
            let mut p = Dictionary::new();
            p.insert("ConnectionType".into(), kind.into());
            p.insert("SerialNumber".into(), serial.into());
            let mut d = Dictionary::new();
            d.insert("Properties".into(), Value::Dictionary(p));
            d.insert("DeviceID".into(), id.into());
            Value::Dictionary(d)
        };
        let list = [
            device(1, "ab-c", "USB"),
            device(2, "xyz", "USB"),
            device(3, "abc", "Network"),
            device(4, "none", "USB"),
        ];
        let info = serde_json::json!({"result":{"devices":[
            {"hardwareProperties":{"udid":"ABC"},"connectionProperties":{"pairingState":"paired"}},
            {"hardwareProperties":{"udid":"xyz"},"connectionProperties":{"pairingState":"unpaired"}}
        ]}});
        let phones = parse(&list, &info).unwrap();
        assert_eq!(
            phones.iter().map(|p| p.pairing).collect::<Vec<_>>(),
            [Pairing::Paired, Pairing::Unpaired, Pairing::Unknown]
        );
        assert_eq!(
            parse(&list, &serde_json::Value::Null).unwrap()[0].pairing,
            Pairing::Unknown
        );
        assert!(parse(&[], &info).unwrap().is_empty());
    }
    #[test]
    fn malformed_response_rejected() {
        for n in [8u32, 9_999_999] {
            let mut data = vec![0; 16];
            data[..4].copy_from_slice(&n.to_le_bytes());
            assert!(read_reply(&mut data.as_slice()).is_err());
        }
    }
}
