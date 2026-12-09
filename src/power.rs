//! IOKit power assertions, the same mechanism `caffeinate` uses.
//! macOS drops an assertion when its process exits, so a crash never leaves the Mac awake.

use core_foundation::base::TCFType;
use core_foundation::string::{CFString, CFStringRef};

type IOPMAssertionID = u32;
type IOReturn = i32;

const IOPM_ASSERTION_LEVEL_ON: u32 = 255;
const IO_RETURN_SUCCESS: IOReturn = 0;

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPMAssertionCreateWithName(
        assertion_type: CFStringRef,
        level: u32,
        name: CFStringRef,
        id: *mut IOPMAssertionID,
    ) -> IOReturn;
    fn IOPMAssertionRelease(id: IOPMAssertionID) -> IOReturn;
}

#[derive(Clone, Copy)]
pub enum Kind {
    /// The system stays awake; the display may still sleep.
    System,
    /// The display stays on, which also keeps the system awake.
    Display,
}

/// Held for as long as the Mac should stay awake. Dropping it releases the assertion.
pub struct Assertion(IOPMAssertionID);

impl Assertion {
    pub fn new(kind: Kind) -> Result<Self, String> {
        let assertion_type = CFString::new(match kind {
            Kind::System => "PreventUserIdleSystemSleep",
            Kind::Display => "PreventUserIdleDisplaySleep",
        });
        let name = CFString::new("Awake is keeping this Mac awake");
        let mut id = 0;
        // SAFETY: both CFStrings outlive the call and `id` is a valid out pointer.
        let rc = unsafe {
            IOPMAssertionCreateWithName(
                assertion_type.as_concrete_TypeRef(),
                IOPM_ASSERTION_LEVEL_ON,
                name.as_concrete_TypeRef(),
                &mut id,
            )
        };
        if rc == IO_RETURN_SUCCESS {
            Ok(Self(id))
        } else {
            Err(format!(
                "IOPMAssertionCreateWithName failed with code {rc:#x}"
            ))
        }
    }
}

impl Drop for Assertion {
    fn drop(&mut self) {
        // SAFETY: the id came from a successful IOPMAssertionCreateWithName call.
        unsafe { IOPMAssertionRelease(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    /// Looks only at this test process's assertions, so a running Awake.app does not count.
    fn listed() -> bool {
        let out = Command::new("pmset")
            .args(["-g", "assertions"])
            .output()
            .unwrap();
        let pid = format!("pid {}(", std::process::id());
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .any(|line| line.contains(&pid) && line.contains("Awake is keeping this Mac awake"))
    }

    #[test]
    fn assertion_is_visible_to_pmset_until_dropped() {
        let a = Assertion::new(Kind::System).unwrap();
        assert!(listed());
        drop(a);
        assert!(!listed());
    }
}
