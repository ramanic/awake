//! Native dialogs and notifications through `osascript`, which avoids pulling in a GUI toolkit.

use std::process::Command;

fn applescript_string(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

fn osascript(lines: &[String]) -> Result<String, String> {
    let mut cmd = Command::new("/usr/bin/osascript");
    for line in lines {
        cmd.arg("-e").arg(line);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("Could not run osascript: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub fn notify(title: &str, message: &str) {
    let _ = osascript(&[format!(
        "display notification {} with title {}",
        applescript_string(message),
        applescript_string(title)
    )]);
}

/// Shows a warning without blocking the caller, so the menu and timers keep running.
pub fn alert(message: &str) {
    let message = message.to_string();
    std::thread::spawn(move || alert_and_wait(&message));
}

/// Shows a warning and returns when the user closes it.
pub fn alert_and_wait(message: &str) {
    let _ = osascript(&[
        "activate".into(),
        format!(
            "display alert \"Awake\" message {} as warning",
            applescript_string(message)
        ),
    ]);
}

/// Asks for text. Returns `None` when the user cancels.
pub fn ask(prompt: &str, default: &str) -> Option<String> {
    osascript(&[
        "activate".into(),
        format!(
            "text returned of (display dialog {} default answer {} with title \"Awake\")",
            applescript_string(prompt),
            applescript_string(default)
        ),
    ])
    .ok()
}

/// Runs a shell command as root after the standard macOS administrator prompt.
pub fn run_as_admin(shell: &str, prompt: &str) -> Result<(), String> {
    osascript(&[format!(
        "do shell script {} with prompt {} with administrator privileges",
        applescript_string(shell),
        applescript_string(prompt)
    )])
    .map(|_| ())
}
