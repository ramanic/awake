//! Lid-closed mode through `pmset disablesleep`.
//!
//! Power assertions cannot stop a Mac on battery from sleeping when the lid closes, so this
//! mode needs root. A one-time setup installs a sudoers rule that allows exactly
//! `pmset -a disablesleep 0` and `pmset -a disablesleep 1` without a password. Without the rule
//! the app could not turn the mode off when a timer ends while the lid is closed, because
//! nobody can answer a password prompt.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use crate::dialog;

const SUDOERS_FILE: &str = "/etc/sudoers.d/awake";
const PMSET: &str = "/usr/bin/pmset";

pub fn is_permitted() -> bool {
    Command::new("/usr/bin/sudo")
        .args(["-n", "-l", PMSET, "-a", "disablesleep", "0"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Installs the sudoers rule after the standard macOS administrator prompt.
pub fn install_permission() -> Result<(), String> {
    let user = std::env::var("USER").map_err(|_| "USER is not set".to_string())?;
    if user.is_empty()
        || !user
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    {
        return Err(format!("Unexpected user name {user:?}"));
    }

    let tmp = std::env::temp_dir().join(format!("awake-sudoers-{}", std::process::id()));
    let tmp_str = tmp.to_str().ok_or("Temp path is not UTF-8")?;
    if tmp_str.contains(['\'', '"', '\\']) {
        return Err(format!("Unexpected temp path {tmp_str:?}"));
    }
    let rule = format!(
        "# Installed by Awake. Lets it toggle lid-closed sleep without a password.\n\
         {user} ALL=(root) NOPASSWD: {PMSET} -a disablesleep 1, {PMSET} -a disablesleep 0\n"
    );
    fs::write(&tmp, rule).map_err(|e| format!("Could not write {tmp_str}: {e}"))?;

    // visudo checks the syntax first so a bad file can never lock the user out of sudo.
    let script = format!(
        "/usr/sbin/visudo -cf '{tmp_str}' && \
         /usr/bin/install -m 0440 -o root -g wheel '{tmp_str}' {SUDOERS_FILE}"
    );
    let result = dialog::run_as_admin(
        &script,
        "Awake needs one-time permission to keep your Mac awake with the lid closed.",
    );
    let _ = fs::remove_file(&tmp);
    result
}

pub fn set_sleep_disabled(disabled: bool) -> Result<(), String> {
    let status = Command::new("/usr/bin/sudo")
        .args([
            "-n",
            PMSET,
            "-a",
            "disablesleep",
            if disabled { "1" } else { "0" },
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("Could not run sudo: {e}"))?;
    if !status.success() {
        return Err(
            "pmset was refused. Turn lid-closed mode off and on to set it up again.".into(),
        );
    }

    // The marker lets the next launch undo the setting if Awake is killed while it is on.
    let marker = marker_path();
    if disabled {
        if let Some(dir) = marker.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let _ = fs::write(&marker, "");
    } else {
        let _ = fs::remove_file(&marker);
    }
    Ok(())
}

/// Turns sleep back on if a previous run was killed while lid-closed mode was active.
pub fn recover_after_crash() {
    if !marker_path().exists() {
        return;
    }
    if set_sleep_disabled(false).is_err() {
        let _ = dialog::run_as_admin(
            &format!("{PMSET} -a disablesleep 0"),
            "Awake quit unexpectedly while lid-closed mode was on. Allow it to turn sleep back on.",
        );
        let _ = fs::remove_file(marker_path());
    }
}

fn marker_path() -> PathBuf {
    let home = std::env::var_os("HOME").unwrap_or_default();
    PathBuf::from(home).join("Library/Application Support/Awake/lid-closed-active")
}
