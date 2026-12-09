//! Everything that differs between operating systems. Each OS module offers the same items:
//! `power::Assertion`, `lid`, `dialog`, `login`, `ui` and `support_dir()`.

#[cfg(not(target_os = "macos"))]
mod desktop;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
pub use windows::*;

#[derive(Clone, Copy)]
pub enum Kind {
    /// The system stays awake; the display may still sleep.
    System,
    /// The display stays on, which also keeps the system awake.
    Display,
}
