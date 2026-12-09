//! Linux through systemd-logind and the desktop's D-Bus services.

use std::path::PathBuf;

use zbus::blocking::Connection;
use zbus::zvariant::OwnedFd;

pub use super::desktop::ui;

/// Where Awake keeps its lock file.
pub fn support_dir() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state")
        })
        .join("awake")
}

/// Takes a logind inhibitor lock. logind holds it until the returned file descriptor closes,
/// which also happens when the process exits, so a crash never leaves the lock behind.
fn logind_inhibit(what: &str, why: &str) -> Result<OwnedFd, String> {
    let conn = Connection::system().map_err(|e| format!("Could not reach D-Bus: {e}"))?;
    let reply = conn
        .call_method(
            Some("org.freedesktop.login1"),
            "/org/freedesktop/login1",
            Some("org.freedesktop.login1.Manager"),
            "Inhibit",
            &(what, "Awake", why, "block"),
        )
        .map_err(|e| format!("logind refused the {what} inhibitor: {e}"))?;
    reply
        .body()
        .deserialize::<OwnedFd>()
        .map_err(|e| format!("Unexpected reply from logind: {e}"))
}

pub mod power {
    use zbus::blocking::Connection;
    use zbus::zvariant::OwnedFd;

    use crate::platform::Kind;

    /// Held for as long as the computer should stay awake. Dropping it releases everything.
    pub struct Assertion {
        _sleep: OwnedFd,
        screensaver: Option<ScreenSaver>,
    }

    impl Assertion {
        pub fn new(kind: Kind) -> Result<Self, String> {
            let (what, screensaver) = match kind {
                Kind::System => ("sleep", None),
                Kind::Display => ("sleep:idle", ScreenSaver::inhibit()),
            };
            let sleep = super::logind_inhibit(what, "Keeping the computer awake")?;
            Ok(Self {
                _sleep: sleep,
                screensaver,
            })
        }
    }

    impl Drop for Assertion {
        fn drop(&mut self) {
            if let Some(s) = self.screensaver.take() {
                s.release();
            }
        }
    }

    /// Stops the screen from blanking. KDE, XFCE and most others offer the freedesktop
    /// ScreenSaver interface; GNOME offers its own session manager call instead. Both drop
    /// the inhibition when the D-Bus connection closes, so the connection is kept open.
    struct ScreenSaver {
        conn: Connection,
        gnome: bool,
        cookie: u32,
    }

    impl ScreenSaver {
        fn inhibit() -> Option<Self> {
            let conn = Connection::session().ok()?;
            let freedesktop = conn
                .call_method(
                    Some("org.freedesktop.ScreenSaver"),
                    "/org/freedesktop/ScreenSaver",
                    Some("org.freedesktop.ScreenSaver"),
                    "Inhibit",
                    &("Awake", "Keeping the display on"),
                )
                .and_then(|r| r.body().deserialize::<u32>());
            if let Ok(cookie) = freedesktop {
                return Some(Self {
                    conn,
                    gnome: false,
                    cookie,
                });
            }
            // Flag 8 asks GNOME not to treat the session as idle.
            let cookie = conn
                .call_method(
                    Some("org.gnome.SessionManager"),
                    "/org/gnome/SessionManager",
                    Some("org.gnome.SessionManager"),
                    "Inhibit",
                    &("awake", 0u32, "Keeping the display on", 8u32),
                )
                .and_then(|r| r.body().deserialize::<u32>())
                .ok()?;
            Some(Self {
                conn,
                gnome: true,
                cookie,
            })
        }

        fn release(self) {
            let _ = if self.gnome {
                self.conn.call_method(
                    Some("org.gnome.SessionManager"),
                    "/org/gnome/SessionManager",
                    Some("org.gnome.SessionManager"),
                    "Uninhibit",
                    &(self.cookie,),
                )
            } else {
                self.conn.call_method(
                    Some("org.freedesktop.ScreenSaver"),
                    "/org/freedesktop/ScreenSaver",
                    Some("org.freedesktop.ScreenSaver"),
                    "UnInhibit",
                    &(self.cookie,),
                )
            };
        }
    }
}

/// Lid-closed mode through logind's handle-lid-switch inhibitor. polkit allows it for the
/// active local session without a password, and logind drops it when Awake exits.
pub mod lid {
    use std::sync::Mutex;

    use zbus::zvariant::OwnedFd;

    static LOCK: Mutex<Option<OwnedFd>> = Mutex::new(None);

    pub fn is_permitted() -> bool {
        true
    }

    pub fn install_permission() -> Result<(), String> {
        Ok(())
    }

    pub fn set_sleep_disabled(disabled: bool) -> Result<(), String> {
        let mut lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        *lock = if disabled {
            Some(super::logind_inhibit(
                "handle-lid-switch",
                "Keeping the computer awake with the lid closed",
            )?)
        } else {
            None
        };
        Ok(())
    }

    /// Nothing to recover: logind releases the inhibitor when the process exits.
    pub fn recover_after_crash() {}
}

pub mod dialog {
    use std::collections::HashMap;

    use zbus::blocking::Connection;
    use zbus::zvariant::Value;

    pub use crate::platform::desktop::dialog::*;

    /// Desktop notification through the freedesktop Notifications service.
    pub fn notify(title: &str, message: &str) {
        let Ok(conn) = Connection::session() else {
            return;
        };
        let hints: HashMap<&str, Value> = HashMap::new();
        let _ = conn.call_method(
            Some("org.freedesktop.Notifications"),
            "/org/freedesktop/Notifications",
            Some("org.freedesktop.Notifications"),
            "Notify",
            &(
                "Awake",
                0u32,
                "awake",
                title,
                message,
                Vec::<&str>::new(),
                hints,
                -1i32,
            ),
        );
    }
}

/// Start at login through an XDG autostart entry.
pub mod login {
    use std::fs;
    use std::path::PathBuf;

    fn entry_path() -> PathBuf {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
            })
            .join("autostart/awake.desktop")
    }

    pub fn is_enabled() -> bool {
        entry_path().exists()
    }

    /// Points the autostart entry at this copy of the app, in case it moved.
    pub fn refresh_path() {
        if is_enabled() {
            let _ = set_enabled(true);
        }
    }

    pub fn set_enabled(enabled: bool) -> Result<(), String> {
        let path = entry_path();
        if !enabled {
            return match fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                _ => Ok(()),
            };
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let exe = exe.to_str().ok_or("App path is not UTF-8")?;
        // The desktop entry spec wants quoted arguments with these characters escaped.
        let exe = exe
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('`', "\\`")
            .replace('$', "\\$");
        let entry = format!(
            "[Desktop Entry]\nType=Application\nName=Awake\nComment=Keep the computer awake\n\
             Exec=\"{exe}\"\nIcon=awake\nTerminal=false\nX-GNOME-Autostart-enabled=true\n"
        );
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        fs::write(&path, entry).map_err(|e| e.to_string())
    }
}
