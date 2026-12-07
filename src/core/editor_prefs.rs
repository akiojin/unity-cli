//! Read-only access to Unity `EditorPrefs`.
//!
//! Settings that belong to the CLI on this computer rather than to a Unity
//! project (auto-update on/off, ...) are kept in `EditorPrefs`, edited from
//! Project Settings > Unity CLI Bridge. The CLI has to honour them when no
//! Editor is running, so it reads the store Unity writes:
//!
//! - Windows: `HKCU\Software\Unity Technologies\Unity Editor 5.x`, one value per
//!   key named `<key>_h<hash>`
//! - macOS: the `com.unity3d.UnityEditor5.x` preferences domain
//! - Linux: `~/.local/share/unity3d/prefs` (XML)
//!
//! The CLI never writes there. A value that is missing or unreadable is `None`
//! and the caller falls back to its default.

/// `EditorPrefs` key of the auto-update switch (bool, default on).
pub const AUTO_UPDATE_KEY: &str = "UnityCli.Cli.AutoUpdate";

/// The value stored for a bool key, or `None` when it was never set.
pub fn read_bool(key: &str) -> Option<bool> {
    #[cfg(test)]
    {
        test_support::read(key)
    }
    #[cfg(not(test))]
    {
        read_int(key).map(|value| value != 0)
    }
}

/// Registry value name Unity uses for `key`: the key, `_h`, and the key's hash
/// (djb2 with xor) in decimal.
#[cfg_attr(not(windows), allow(dead_code))]
fn registry_value_name(key: &str) -> String {
    let hash = key.bytes().fold(5381u32, |hash, byte| {
        hash.wrapping_mul(33) ^ u32::from(byte)
    });
    format!("{key}_h{hash}")
}

/// Value of an int/bool key in the Linux `prefs` XML file.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_linux_prefs(text: &str, key: &str) -> Option<i64> {
    let pattern = format!(
        r#"<pref\s+name="{}"\s+type="int"\s*>\s*(-?\d+)\s*</pref>"#,
        regex::escape(&xml_escape(key))
    );
    let captures = regex::Regex::new(&pattern).ok()?.captures(text)?;
    captures.get(1)?.as_str().parse().ok()
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Value printed by `defaults read <domain> <key>` for an int/bool key.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn parse_defaults_output(output: &str) -> Option<i64> {
    match output.trim() {
        "true" | "YES" => Some(1),
        "false" | "NO" => Some(0),
        number => number.parse().ok(),
    }
}

#[cfg(all(windows, not(test)))]
fn read_int(key: &str) -> Option<i64> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    let subkey = wide(r"Software\Unity Technologies\Unity Editor 5.x");
    let name = wide(&registry_value_name(key));
    let mut value = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: both strings are NUL-terminated and outlive the call; `value`
    // is a u32 and `size` holds its size, which is what RRF_RT_REG_DWORD
    // writes.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut value as *mut u32).cast(),
            &mut size,
        )
    };
    (status == ERROR_SUCCESS).then_some(i64::from(value))
}

#[cfg(all(target_os = "macos", not(test)))]
fn read_int(key: &str) -> Option<i64> {
    // `defaults` goes through cfprefsd, so it also sees a value the Editor
    // has set but not yet flushed to the plist file.
    let output = std::process::Command::new("/usr/bin/defaults")
        .args(["read", "com.unity3d.UnityEditor5.x", key])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_defaults_output(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(all(target_os = "linux", not(test)))]
fn read_int(key: &str) -> Option<i64> {
    let path = dirs::home_dir()?.join(".local/share/unity3d/prefs");
    parse_linux_prefs(&std::fs::read_to_string(path).ok()?, key)
}

#[cfg(all(not(any(windows, target_os = "macos", target_os = "linux")), not(test)))]
fn read_int(_key: &str) -> Option<i64> {
    None
}

/// Unit tests never read the developer's real `EditorPrefs`: they see only
/// what the current test thread stored here.
#[cfg(test)]
pub(crate) mod test_support {
    use std::cell::RefCell;
    use std::collections::HashMap;

    thread_local! {
        static PREFS: RefCell<HashMap<String, bool>> = RefCell::new(HashMap::new());
    }

    pub(super) fn read(key: &str) -> Option<bool> {
        PREFS.with(|prefs| prefs.borrow().get(key).copied())
    }

    /// Stores `value` for `key` on this thread until the guard is dropped.
    pub(crate) struct PrefGuard(String);

    pub(crate) fn set(key: &str, value: bool) -> PrefGuard {
        PREFS.with(|prefs| prefs.borrow_mut().insert(key.to_string(), value));
        PrefGuard(key.to_string())
    }

    impl Drop for PrefGuard {
        fn drop(&mut self) {
            PREFS.with(|prefs| prefs.borrow_mut().remove(&self.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_value_name_matches_what_unity_writes() {
        // Names taken from a real `Unity Editor 5.x` registry key.
        assert_eq!(
            registry_value_name("ClearOnPlay"),
            "ClearOnPlay_h3036415705"
        );
        assert_eq!(
            registry_value_name("kAutoRefreshMode"),
            "kAutoRefreshMode_h2874646975"
        );
        assert_eq!(
            registry_value_name("UnityCli.AssetEditing.Active"),
            "UnityCli.AssetEditing.Active_h3180682044"
        );
    }

    #[test]
    fn linux_prefs_value_is_read_by_exact_key() {
        let text = concat!(
            "<unity_prefs version_major=\"1\" version_minor=\"1\">\n",
            "\t<pref name=\"UnityCli.Cli.AutoUpdateX\" type=\"int\">1</pref>\n",
            "\t<pref name=\"UnityCli.Cli.AutoUpdate\" type=\"int\">0</pref>\n",
            "\t<pref name=\"Some.String\" type=\"string\">MQ==</pref>\n",
            "</unity_prefs>\n",
        );
        assert_eq!(parse_linux_prefs(text, AUTO_UPDATE_KEY), Some(0));
        assert_eq!(parse_linux_prefs(text, "UnityCli.Cli.AutoUpdateX"), Some(1));
        assert_eq!(parse_linux_prefs(text, "UnityCli.Cli"), None);
        // A string pref is not a bool.
        assert_eq!(parse_linux_prefs(text, "Some.String"), None);
        // `.` in a key is literal, not a wildcard.
        assert_eq!(parse_linux_prefs(text, "UnityCli-Cli-AutoUpdate"), None);
        assert_eq!(parse_linux_prefs("", AUTO_UPDATE_KEY), None);
    }

    #[test]
    fn defaults_output_is_read_as_a_number_or_bool() {
        assert_eq!(parse_defaults_output("1\n"), Some(1));
        assert_eq!(parse_defaults_output("0\n"), Some(0));
        assert_eq!(parse_defaults_output("true\n"), Some(1));
        assert_eq!(parse_defaults_output("NO\n"), Some(0));
        assert_eq!(parse_defaults_output(""), None);
        assert_eq!(parse_defaults_output("(\n  a\n)\n"), None);
    }

    #[test]
    fn unit_tests_see_only_their_own_prefs() {
        assert_eq!(read_bool(AUTO_UPDATE_KEY), None);
        {
            let _pref = test_support::set(AUTO_UPDATE_KEY, false);
            assert_eq!(read_bool(AUTO_UPDATE_KEY), Some(false));
        }
        assert_eq!(read_bool(AUTO_UPDATE_KEY), None);
    }
}
