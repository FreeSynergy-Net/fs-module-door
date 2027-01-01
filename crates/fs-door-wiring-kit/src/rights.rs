//! Rights held in memory, for rows.
//!
//! Pattern: Fake (a test double of the `RightsSource` port).

use std::time::Duration;

use fs_connection_local_contract::ActorId;
use fs_door_guard::{FactsFailure, GuardRevision, PositiveRef, Truth};
use fs_door_wiring::RightsSource;

/// Who is in which group; what it does not list is not a right (`No`).
#[derive(Clone, Debug, Default)]
pub struct InMemoryRights {
    /// The actors that are members of every group asked.
    pub members: Vec<ActorId>,
    /// When true every read fails (an unreadable source).
    pub unreadable: bool,
    /// How long a read takes (to row the deadline).
    pub delay: Option<Duration>,
}

impl RightsSource for InMemoryRights {
    fn holds(
        &self,
        _rev: GuardRevision,
        actor: &ActorId,
        base: &PositiveRef,
    ) -> Result<Truth, FactsFailure> {
        if let Some(delay) = self.delay {
            std::thread::sleep(delay);
        }
        if self.unreadable {
            return Err(FactsFailure::Unreadable);
        }
        Ok(match base {
            PositiveRef::MemberOf(_) | PositiveRef::ActiveMemberOf(_) => {
                if self.members.contains(actor) {
                    Truth::Yes
                } else {
                    Truth::No
                }
            }
            _ => Truth::No,
        })
    }
}
