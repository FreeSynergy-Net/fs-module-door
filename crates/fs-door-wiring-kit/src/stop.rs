//! A stop source for the rows of a host: a fixed state, never stale.
//!
//! Pattern: Test double of the read-only port `StopSource`. Test support only (see the crate header).

use std::time::Duration;

use fs_core_value::{CheckedName, CommandWord, ModuleName};
use fs_door_guard::{Capability, StopGuard, StopReading, StopSource, StopState, StopUnreadable};

/// A stop source that always answers `state`, read just now.
pub struct FixedStop(pub StopState);

impl StopSource for FixedStop {
    fn reading(&self) -> Result<StopReading, StopUnreadable> {
        Ok(StopReading {
            state: self.0,
            age: Duration::ZERO,
            id: 0,
        })
    }
}

/// A stop guard over a stop that is never pulled; the reopen word is `fs-module-guard.reopen`.
///
/// # Panics
/// Never: the names are constants that parse.
#[must_use]
pub fn open_stop_guard() -> StopGuard {
    StopGuard::new(
        Box::new(FixedStop(StopState::Open)),
        Capability::new(
            ModuleName::parse("fs-module-guard").expect("a module"),
            CommandWord::parse("reopen").expect("a word"),
        ),
        Duration::from_secs(3),
    )
}
