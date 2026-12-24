//! USB-only Android Debug Bridge. Never pass a build credential to adb.
use super::device::DeviceTargetError;
use anyhow::{ensure, Context, Result};
use std::{
    env,
    path::PathBuf,
    process::{Command, Output},
};

#[derive(Debug, Clone)]
pub struct Adb(pub PathBuf);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub serial: String,
    pub status: String,
}

fn parse_devices(text: &str) -> Vec<Device> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let serial = fields.next()?;
            let status = fields.next()?;
            // TCP endpoints, mDNS services and local emulators are not USB devices.
            if !matches!(status, "device" | "unauthorized" | "offline")
                || serial.starts_with("emulator-")
                || serial.contains("_adb-tls-")
                || !serial
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
                || matches!(serial, "." | "..")
            {
                return None;
            }
            Some(Device {
                serial: serial.into(),
                status: status.into(),
            })
        })
        .collect()
}

fn has_forward(text: &str, serial: &str, local: u16, remote: u16) -> bool {
    text.lines().any(|line| {
        line.split_whitespace()
            .eq([serial, &format!("tcp:{local}"), &format!("tcp:{remote}")])
    })
}

impl Adb {
    pub fn find() -> Result<Self> {
        let exe = if cfg!(windows) { "adb.exe" } else { "adb" };
        let explicit = crate::config::read_env(&["UNITY_CLI_ADB_PATH"]);
        let paths = ["ANDROID_HOME", "ANDROID_SDK_ROOT"]
            .into_iter()
            .filter_map(env::var_os)
            .map(|p| PathBuf::from(p).join("platform-tools").join(exe))
            .chain(env::split_paths(&env::var_os("PATH").unwrap_or_default()).map(|p| p.join(exe)))
            .collect::<Vec<_>>();
        explicit
            .map(PathBuf::from)
            .or_else(|| paths.into_iter().find(|p| p.is_file()))
            .filter(|p| p.is_file())
            .map(Self)
            .ok_or_else(|| {
                DeviceTargetError::new(
                    "ADB_NOT_FOUND",
                    "Install Android SDK Platform Tools and set UNITY_CLI_ADB_PATH to adb.",
                )
                .into()
            })
    }

    fn run(&self, serial: Option<&str>, args: &[&str]) -> Result<Output> {
        let mut command = Command::new(&self.0);
        if let Some(s) = serial {
            command.args(["-s", s]);
        }
        command
            .args(args)
            .output()
            .context("Cannot execute adb. Check UNITY_CLI_ADB_PATH and USB debugging.")
    }

    fn text(&self, serial: Option<&str>, args: &[&str]) -> Result<String> {
        let output = self.run(serial, args)?;
        ensure!(
            output.status.success(),
            "adb {} failed. Check the USB cable, unlock the phone and authorize USB debugging.",
            args[0]
        );
        Ok(String::from_utf8(output.stdout)?)
    }

    pub fn devices(&self) -> Result<Vec<Device>> {
        Ok(parse_devices(&self.text(None, &["devices", "-l"])?))
    }

    pub fn packages(&self, s: &str) -> Result<Vec<String>> {
        Ok(self
            .text(Some(s), &["shell", "pm", "list", "packages"])?
            .lines()
            .filter_map(|line| line.trim().strip_prefix("package:").map(str::to_owned))
            .collect())
    }

    pub fn running(&self, s: &str, package: &str) -> Result<bool> {
        ensure!(
            !package.is_empty()
                && package
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.".contains(&b)),
            "Invalid Android package"
        );
        let out = self.run(Some(s), &["shell", "pidof", package])?;
        if out.status.code() == Some(1) && out.stdout.is_empty() && out.stderr.is_empty() {
            return Ok(false);
        }
        ensure!(
            out.status.success(),
            "adb pidof failed. Check USB debugging and reconnect."
        );
        Ok(!String::from_utf8(out.stdout)?.trim().is_empty())
    }

    pub fn owns(&self, s: &str, local: u16, remote: u16) -> Result<bool> {
        Ok(has_forward(
            &self.text(Some(s), &["forward", "--list"])?,
            s,
            local,
            remote,
        ))
    }

    pub fn forward(&self, s: &str, remote: u16) -> Result<u16> {
        // adb allocates a free host port atomically across connected devices.
        let port = self
            .text(
                Some(s),
                &["forward", "--no-rebind", "tcp:0", &format!("tcp:{remote}")],
            )?
            .trim()
            .parse::<u16>()?;
        ensure!(port != 0, "adb did not allocate a local port");
        Ok(port)
    }

    pub fn remove(&self, s: &str, local: u16, remote: u16) -> Result<()> {
        if self.owns(s, local, remote)? {
            self.text(Some(s), &["forward", "--remove", &format!("tcp:{local}")])?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn usb_states_and_forward_ownership() {
        let list=parse_devices("List of devices attached\r\nTEST595 device usb:17825792X product:SCG33_jp_kdi model:SCG33 device:SCG33 transport_id:1\r\nsecond unauthorized\nthird offline\n192.0.2.1:5555 device\nemulator-5554 device\nadb-x._adb-tls-connect._tcp device\n");
        assert_eq!(
            list.iter().map(|d| d.status.as_str()).collect::<Vec<_>>(),
            ["device", "unauthorized", "offline"]
        );
        let rows = "second tcp:16400 tcp:6401\r\nTEST595 tcp:16401 tcp:6400\n";
        assert!(has_forward(rows, "TEST595", 16401, 6400));
        assert!(!has_forward(rows, "TEST595", 16400, 6401));
        assert!(!has_forward(rows, "second", 16400, 6400));
    }
}
