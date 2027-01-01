//! Pattern: Test fixtures (the consents of the owners and the wall clock the rows set).

use std::cell::{Cell, RefCell};

use fs_connection_local_contract::names::ParticipantName;
use fs_core_time::Utc;

use crate::{Consent, Consents, ConsentsFailure, WallClock};

/// The consents of the owners as a row sets them.
pub(super) struct Consenting {
    pub list: RefCell<Vec<Consent>>,
    pub broken: Cell<bool>,
}

impl Consents for Consenting {
    fn consent(&self, seat: &ParticipantName) -> Result<Option<Consent>, ConsentsFailure> {
        if self.broken.get() {
            return Err(ConsentsFailure);
        }
        Ok(self.list.borrow().iter().find(|c| &c.seat == seat).cloned())
    }
}

/// The wall clock of the rows: milliseconds, or unreadable.
pub(super) struct Wall(pub Cell<Option<i64>>);

impl WallClock for Wall {
    fn now(&self) -> Option<Utc> {
        self.0.get().map(Utc::from_millis)
    }
}

/// The wall time the rows start at, and the end of every consent of the default world.
pub(super) const WALL_NOW: i64 = 1_000_000;
pub(super) const CONSENT_END: i64 = 2_000_000;
