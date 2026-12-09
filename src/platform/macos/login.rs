//! Start at login through a per-user LaunchAgent.

use std::fs;
use std::path::PathBuf;

const LABEL: &str = "io.github.ramanic.awake";

fn plist_path() -> PathBuf {
    let home = std::env::var_os("HOME").unwrap_or_default();
    PathBuf::from(home).join(format!("Library/LaunchAgents/{LABEL}.plist"))
}

pub fn is_enabled() -> bool {
    plist_path().exists()
}

/// Points the login item at this copy of the app, in case it moved since the box was ticked.
/// Skipped when macOS runs the app from a temporary translocated path.
pub fn refresh_path() {
    let translocated = std::env::current_exe()
        .is_ok_and(|exe| exe.to_string_lossy().contains("/AppTranslocation/"));
    if is_enabled() && !translocated {
        let _ = set_enabled(true);
    }
}

pub fn set_enabled(enabled: bool) -> Result<(), String> {
    let path = plist_path();
    if !enabled {
        return match fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        };
    }

    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.to_str().ok_or("App path is not UTF-8")?;
    let exe = exe
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{LABEL}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{exe}</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>ProcessType</key>
    <string>Interactive</string>
</dict>
</plist>
"#
    );
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    fs::write(&path, plist).map_err(|e| e.to_string())
}
