//! Windows through power requests, powercfg and the registry.

use std::path::PathBuf;
use std::process::Command;

pub use super::desktop::ui;

/// Where Awake keeps its lock and crash marker.
pub fn support_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Awake")
}

/// A console command that does not flash a console window.
fn quiet(program: &str) -> Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = Command::new(program);
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

pub mod power {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Power::{
        POWER_REQUEST_TYPE, PowerClearRequest, PowerCreateRequest, PowerRequestDisplayRequired,
        PowerRequestSystemRequired, PowerSetRequest,
    };
    use windows_sys::Win32::System::SystemServices::POWER_REQUEST_CONTEXT_VERSION;
    use windows_sys::Win32::System::Threading::{
        POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0,
    };

    use crate::platform::Kind;

    /// A power request, listed by `powercfg /requests` while active. Windows clears it when
    /// the handle closes, which also happens when the process exits.
    pub struct Assertion {
        handle: HANDLE,
        types: &'static [POWER_REQUEST_TYPE],
    }

    impl Assertion {
        pub fn new(kind: Kind) -> Result<Self, String> {
            let types: &'static [POWER_REQUEST_TYPE] = match kind {
                Kind::System => &[PowerRequestSystemRequired],
                Kind::Display => &[PowerRequestSystemRequired, PowerRequestDisplayRequired],
            };
            let mut reason: Vec<u16> = "Awake is keeping this PC awake\0".encode_utf16().collect();
            let context = REASON_CONTEXT {
                Version: POWER_REQUEST_CONTEXT_VERSION,
                Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
                Reason: REASON_CONTEXT_0 {
                    SimpleReasonString: reason.as_mut_ptr(),
                },
            };
            // SAFETY: `context` and the string it points to live until the call returns.
            let handle = unsafe { PowerCreateRequest(&context) };
            if handle == INVALID_HANDLE_VALUE {
                return Err(format!(
                    "PowerCreateRequest failed: {}",
                    std::io::Error::last_os_error()
                ));
            }
            let assertion = Self { handle, types };
            for &t in types {
                // SAFETY: `handle` is a valid power request handle.
                if unsafe { PowerSetRequest(handle, t) } == 0 {
                    return Err(format!(
                        "PowerSetRequest failed: {}",
                        std::io::Error::last_os_error()
                    ));
                }
            }
            Ok(assertion)
        }
    }

    impl Drop for Assertion {
        fn drop(&mut self) {
            // SAFETY: the handle came from PowerCreateRequest and is closed only here.
            unsafe {
                for &t in self.types {
                    PowerClearRequest(self.handle, t);
                }
                CloseHandle(self.handle);
            }
        }
    }
}

/// Lid-closed mode by setting the active power plan's lid action to "Do nothing" and putting
/// the old values back afterwards. Changing the current user's plan needs no administrator
/// rights. The old values are saved to a marker file first, so the next launch can restore
/// them if Awake is killed while the mode is on.
pub mod lid {
    use std::fs;
    use std::path::PathBuf;

    use super::quiet;

    const SETTING: [&str; 3] = ["SCHEME_CURRENT", "SUB_BUTTONS", "LIDACTION"];

    pub fn is_permitted() -> bool {
        true
    }

    pub fn install_permission() -> Result<(), String> {
        Ok(())
    }

    fn marker_path() -> PathBuf {
        super::support_dir().join("lid-action-backup")
    }

    /// Current (plugged in, on battery) lid actions. Labels in powercfg's output are
    /// translated, so this takes the last two hex values, which are always AC then DC.
    fn current() -> Result<(u32, u32), String> {
        let out = quiet("powercfg")
            .arg("/query")
            .args(SETTING)
            .output()
            .map_err(|e| format!("Could not run powercfg: {e}"))?;
        let text = String::from_utf8_lossy(&out.stdout);
        let values: Vec<u32> = text
            .split_whitespace()
            .filter_map(|w| w.strip_prefix("0x"))
            .filter_map(|h| u32::from_str_radix(h, 16).ok())
            .collect();
        match values[..] {
            [.., ac, dc] if out.status.success() => Ok((ac, dc)),
            _ => Err("Could not read the lid setting from powercfg.".into()),
        }
    }

    fn apply(ac: u32, dc: u32) -> Result<(), String> {
        for (flag, value) in [("/setacvalueindex", ac), ("/setdcvalueindex", dc)] {
            let ok = quiet("powercfg")
                .arg(flag)
                .args(SETTING)
                .arg(value.to_string())
                .status()
                .is_ok_and(|s| s.success());
            if !ok {
                return Err("powercfg refused to change the lid setting.".into());
            }
        }
        let ok = quiet("powercfg")
            .args(["/setactive", "SCHEME_CURRENT"])
            .status()
            .is_ok_and(|s| s.success());
        ok.then_some(())
            .ok_or_else(|| "powercfg could not apply the lid setting.".into())
    }

    pub fn set_sleep_disabled(disabled: bool) -> Result<(), String> {
        let marker = marker_path();
        if disabled {
            let (ac, dc) = current()?;
            if let Some(dir) = marker.parent() {
                fs::create_dir_all(dir).map_err(|e| format!("Could not create {dir:?}: {e}"))?;
            }
            fs::write(&marker, format!("{ac} {dc}"))
                .map_err(|e| format!("Could not write {marker:?}: {e}"))?;
            if let Err(e) = apply(0, 0) {
                let _ = restore();
                return Err(e);
            }
            Ok(())
        } else {
            restore()
        }
    }

    fn restore() -> Result<(), String> {
        let marker = marker_path();
        let Ok(saved) = fs::read_to_string(&marker) else {
            return Ok(());
        };
        let values: Vec<u32> = saved
            .split_whitespace()
            .filter_map(|v| v.parse().ok())
            .collect();
        if let [ac, dc] = values[..] {
            apply(ac, dc)?;
        }
        let _ = fs::remove_file(&marker);
        Ok(())
    }

    /// Puts the saved lid action back if a previous run was killed while the mode was on.
    /// `restore` does nothing when no backup exists.
    pub fn recover_after_crash() {
        if let Err(e) = restore() {
            super::dialog::alert(&format!(
                "Could not restore the lid setting from an earlier session: {e}"
            ));
        }
    }
}

pub mod dialog {
    pub use crate::platform::desktop::dialog::*;

    pub fn notify(title: &str, message: &str) {
        let _ = notify_rust::Notification::new()
            .summary(title)
            .body(message)
            .show();
    }
}

/// Start at login through the current user's Run registry key.
pub mod login {
    use super::quiet;

    const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

    pub fn is_enabled() -> bool {
        quiet("reg")
            .args(["query", KEY, "/v", "Awake"])
            .output()
            .is_ok_and(|o| o.status.success())
    }

    /// Points the login entry at this copy of the app, in case it moved.
    pub fn refresh_path() {
        if is_enabled() {
            let _ = set_enabled(true);
        }
    }

    pub fn set_enabled(enabled: bool) -> Result<(), String> {
        let status = if enabled {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let value = format!("\"{}\"", exe.display());
            quiet("reg")
                .args([
                    "add", KEY, "/v", "Awake", "/t", "REG_SZ", "/d", &value, "/f",
                ])
                .output()
        } else if is_enabled() {
            quiet("reg")
                .args(["delete", KEY, "/v", "Awake", "/f"])
                .output()
        } else {
            return Ok(());
        };
        match status {
            Ok(o) if o.status.success() => Ok(()),
            Ok(o) => Err(String::from_utf8_lossy(&o.stderr).trim().to_string()),
            Err(e) => Err(e.to_string()),
        }
    }
}
