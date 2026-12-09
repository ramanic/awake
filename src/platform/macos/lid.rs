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

use super::dialog;

const PMSET: &str = "/usr/bin/pmset";

/// The logged-in user, checked so it is safe to put in a sudoers rule and a shell script.
fn user() -> Result<String, String> {
    let user = std::env::var("USER").map_err(|_| "USER is not set".to_string())?;
    if user.is_empty()
        || !user
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    {
        return Err(format!("Unexpected user name {user:?}"));
    }
    Ok(user)
}

/// One file per user, so a second account on the same Mac does not overwrite the first one's
/// rule. sudo skips files in sudoers.d whose names contain a dot, so dots become underscores.
fn sudoers_file(user: &str) -> String {
    format!("/etc/sudoers.d/awake-{}", user.replace('.', "_"))
}

/// Checks that pmset really runs without a password. `sudo -l` is not enough: an admin with
/// any unrelated NOPASSWD rule can list pmset without a password but still needs one to run
/// it. Callers only ask while lid-closed mode is not applied, when sleep should be enabled
/// anyway, so running the "off" command has no side effect.
pub fn is_permitted() -> bool {
    run_pmset(false)
}

/// Installs the sudoers rule after the standard macOS administrator prompt.
pub fn install_permission() -> Result<(), String> {
    let user = user()?;
    // The rule is written inside the root shell, into a root-owned temp file in sticky /tmp, so
    // no process running as the user can swap the file between the visudo check and install.
    let script = format!(
        "umask 077; t=$(/usr/bin/mktemp /tmp/awake-sudoers.XXXXXX) || exit 1; \
         printf '%s\\n' '# Installed by Awake. Lets it toggle lid-closed sleep without a password.' \
         '{user} ALL=(root) NOPASSWD: {PMSET} -a disablesleep 1, {PMSET} -a disablesleep 0' > \"$t\" \
         && /usr/sbin/visudo -cf \"$t\" \
         && /usr/bin/install -m 0440 -o root -g wheel \"$t\" {file}; \
         rc=$?; rm -f \"$t\"; exit $rc",
        file = sudoers_file(&user)
    );
    dialog::run_as_admin(
        &script,
        "Awake needs one-time permission to keep your Mac awake with the lid closed.",
    )
}

fn run_pmset(disabled: bool) -> bool {
    Command::new("/usr/bin/sudo")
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
        .is_ok_and(|s| s.success())
}

pub fn set_sleep_disabled(disabled: bool) -> Result<(), String> {
    // The marker lets the next launch undo the setting if Awake is killed while it is on, so it
    // must exist before sleep is disabled.
    let marker = marker_path();
    if disabled {
        if let Some(dir) = marker.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("Could not create {dir:?}: {e}"))?;
        }
        fs::write(&marker, "").map_err(|e| format!("Could not write {marker:?}: {e}"))?;
    }
    if !run_pmset(disabled) {
        if disabled {
            let _ = fs::remove_file(&marker);
        }
        return Err(
            "pmset was refused. Turn lid-closed mode off and on to set it up again.".into(),
        );
    }
    if !disabled {
        let _ = fs::remove_file(&marker);
    }
    Ok(())
}

/// Turns sleep back on if a previous run was killed while lid-closed mode was active.
/// The marker stays until sleep is really back on, so a cancelled prompt is retried next launch.
pub fn recover_after_crash() {
    if !marker_path().exists() || set_sleep_disabled(false).is_ok() {
        return;
    }
    let restored = dialog::run_as_admin(
        &format!("{PMSET} -a disablesleep 0"),
        "Awake quit unexpectedly while lid-closed mode was on. Allow it to turn sleep back on.",
    );
    if restored.is_ok() {
        let _ = fs::remove_file(marker_path());
    } else {
        dialog::alert(
            "Sleep is still disabled from an earlier session. Run \"sudo pmset -a disablesleep 0\" \
             in Terminal, or open Awake again to retry.",
        );
    }
}

fn marker_path() -> PathBuf {
    super::support_dir().join("lid-closed-active")
}
