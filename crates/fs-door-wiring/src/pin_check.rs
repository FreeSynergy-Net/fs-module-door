//! The real [`PinCheck`]: the door's plan key is pinned for the role `plan` in the trusted-keys file the install helper reads.
//!
//! Pattern: Adapter of the port [`PinCheck`] over [`TrustedKeys::load_system`]. The file is read again at every question (the file is the
//! whole trust and may change between two prompts), through the same loader and the same floor as the helper, so the answer is "the helper
//! would accept a signature of this key" and never a guess. Fail closed: a file that does not load, a key that is not pinned, revoked or
//! outside its window, and a clock behind the file all answer `false`.

use std::path::PathBuf;

use fs_core_time::Utc;
use fs_door_signing::{Role, TrustedKeys};

use crate::PinCheck;

/// The wall clock the window of a key is judged by.
pub trait WallClock: Send + Sync {
    /// Now, in UTC.
    fn now(&self) -> Utc;
}

/// Whether the plan key of the door is pinned in the system's trusted-keys file.
pub struct TrustedFilePin<C> {
    file: PathBuf,
    fingerprint: String,
    clock: C,
}

impl<C> TrustedFilePin<C> {
    /// The check for the key with `fingerprint` (lower-case hex, as `PlanKeyFile::public` gives it) in `file` (a path below the system
    /// data place: any other path is refused by the loader, and the answer is `false`).
    #[must_use]
    pub fn new(file: impl Into<PathBuf>, fingerprint: impl Into<String>, clock: C) -> Self {
        Self {
            file: file.into(),
            fingerprint: fingerprint.into(),
            clock,
        }
    }
}

impl<C: WallClock> PinCheck for TrustedFilePin<C> {
    fn plan_key_is_pinned(&self) -> bool {
        TrustedKeys::load_system(&self.file)
            .is_ok_and(|keys| keys.pins(Role::Plan, &self.fingerprint, self.clock.now()))
    }
}
