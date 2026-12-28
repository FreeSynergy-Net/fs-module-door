//! The switch an AI session depends on, read LIVE.
//!
//! Pattern: Port (read-only). `fs.mcp.enabled` is a human-only setting, read at every login and at every check, never cached in a
//! session, so the switch takes effect on the next call. The emergency stop is NOT a switch here: it is the one stop state of the door
//! (`fs_door_guard::StopGuard::seats_held`), so there is no second path.

/// A switch could not be read: the answer is "closed".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwitchesFailure;

/// The live switches.
pub trait Switches {
    /// Whether `fs.mcp.enabled` is on.
    ///
    /// # Errors
    /// [`SwitchesFailure`] when it cannot be read.
    fn mcp_enabled(&self) -> Result<bool, SwitchesFailure>;
}
