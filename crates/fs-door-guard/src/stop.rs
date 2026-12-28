//! The emergency stop of the door: one state, read first in every step, for every actor.
//!
//! Pattern: Chain of Responsibility (the FIRST link, before the evaluator and every module operator) over a read-only Port
//! ([`StopSource`]). Fail closed everywhere: a state that cannot be read, or that was read longer ago than the ceiling, refuses; so
//! does a door that has not read the state yet (an unknown state counts as stopped, never "open by default"). While the stop is pulled
//! only ONE word passes: the reopen word of the guard module, from a person acting alone (not a run, not a seat). Whether that person
//! really sits at a human seat with person input is the rule of the reopen word's own guard, which runs after this link.
//!
//! The source has no write method: the stop and the reopen are written by the guard module's human-only words, never through the door.

use std::time::Duration;

use crate::module_operator::ActingKind;
use crate::origin::acting_kind;
use crate::{ActorFacts, Capability, OperatorRef, RefusalCode, Refused, Target};

/// Whom the stop holds back.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopScope {
    /// Every actor.
    All,
    /// Only the seats (AI and machine); persons keep working.
    Seats,
}

/// The state of the stop.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopState {
    /// Nothing is stopped.
    Open,
    /// The stop is pulled for this scope.
    Stopped(StopScope),
}

/// The state with its age: how long ago the source read it, on the source's own monotonic clock (so the door and the source share no clock).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StopReading {
    /// The state.
    pub state: StopState,
    /// How long ago the source read the state.
    pub age: Duration,
    /// The identity of the stop that is pulled: every new stop has an id no earlier stop had (it only grows); `0` while nothing is
    /// stopped. The break-glass reopen names this id, so a file left over from an earlier stop never reopens a later one.
    pub id: u64,
}

/// The state cannot be read: the door refuses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StopUnreadable;

/// Pattern: Port (read-only) - where the door reads the stop. The source keeps the state in memory, refreshes it on a change notice and
/// at least as often as the ceiling; it answers `Err` while it has not read the state yet.
pub trait StopSource: Send + Sync {
    /// The state as the source last read it.
    ///
    /// # Errors
    /// [`StopUnreadable`]: the door refuses.
    fn reading(&self) -> Result<StopReading, StopUnreadable>;
}

/// The first link of the chain.
pub struct StopGuard {
    source: Box<dyn StopSource>,
    reopen: Capability,
    ceiling: Duration,
}

impl StopGuard {
    /// A stop guard over `source`; `reopen` is the one word that passes while stopped; a reading older than `ceiling` refuses.
    #[must_use]
    pub fn new(source: Box<dyn StopSource>, reopen: Capability, ceiling: Duration) -> Self {
        Self {
            source,
            reopen,
            ceiling,
        }
    }

    /// Whether the seats (AI and machine) are held back now, for either scope: a stop that is pulled, a state that cannot be read or one
    /// that is older than the ceiling all say yes (fail closed). The AI session book asks this at every login and every check, so there
    /// is ONE stop state and no second switch.
    #[must_use]
    pub fn seats_held(&self) -> bool {
        match self.source.reading() {
            Ok(reading) => {
                reading.age > self.ceiling || matches!(reading.state, StopState::Stopped(_))
            }
            Err(StopUnreadable) => true,
        }
    }

    /// Whether the step may go on.
    ///
    /// # Errors
    /// [`Refused`] with `StopUnreadable`, `StopStale` or `Stopped` (always by the door).
    pub fn judge(&self, facts: &dyn ActorFacts, target: &Target) -> Result<(), Refused> {
        let no = |code| Refused::new(OperatorRef::door(), code);
        let reading = self
            .source
            .reading()
            .map_err(|_| no(RefusalCode::StopUnreadable))?;
        if reading.age > self.ceiling {
            return Err(no(RefusalCode::StopStale));
        }
        let StopState::Stopped(scope) = reading.state else {
            return Ok(());
        };
        let acting = acting_kind(facts.actor(), facts.origin_acting(), facts.is_run());
        let holds = match scope {
            StopScope::All => true,
            StopScope::Seats => !matches!(acting, ActingKind::Person),
        };
        let reopening = acting == ActingKind::Person && target.capability_word() == &self.reopen;
        if holds && !reopening {
            return Err(no(RefusalCode::Stopped));
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "stop_tests.rs"]
mod tests;
