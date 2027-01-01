//! The narrow port through which the guard module asks the door to raise the rights epoch.
//!
//! Pattern: Capability object over [`EpochRaiser`] (tighten only). It has NO argument that names a number or a target: the door picks the
//! number (the raiser counts), the caller names only a reason. It is built here, at wiring time, and handed to the guard module's entry
//! and to nobody else, so "who may call it" is decided by who holds it, never by a name in the call. Only a revoke or a stop uses it,
//! never a release (a release only widens through the registry revision).
//!
//! Rules: a STOP raises at once, never delayed and never counted against the rate bound. A REVOKE raises at once unless the last raise
//! was less than the gap ago; then it is folded into the next raise ([`NotRaised::Folded`]: the caller answers "not yet", the release
//! reads refused through the new registry revision, and [`EpochRequests::due`] raises once when the gap has passed). A raise that cannot be
//! signed is OWED: the next call, of any reason, retries it first.

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use crate::{EpochRaiser, EpochSink};

/// Why the epoch is asked for. The only two reasons there are.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EpochReason {
    /// A release was revoked.
    Revoke,
    /// The emergency stop was pulled.
    Stop,
}

/// The epoch did not rise (yet); the caller must NOT answer ok.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotRaised {
    /// A revoke over the rate: folded into the next raise, which [`EpochRequests::due`] makes.
    Folded,
    /// The event could not be signed: the raise is owed and is retried first by the next call.
    Owed,
    /// The event could not be signed AND the owed raise could not be written down: a restart now would lose it, so the caller must treat
    /// the request as failed hard (the audit names this outcome on its own).
    Unrecorded,
}

/// Where the door writes who asked and what came of it (the audit of the door; the asker is the guard module).
pub trait EpochAudit: Send + Sync {
    /// One request and its outcome.
    fn asked(&self, reason: EpochReason, raised: Result<(), NotRaised>);

    /// The pending state could not be written down (the intent before a raise); the raise was still tried, which is the safe direction. A
    /// failure is never silent.
    fn store_failed(&self);
}

/// The raises that are still to be made: what must survive a restart of the door.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pending {
    /// A raise that could not be signed.
    pub owed: bool,
    /// A revoke that was folded into the next raise.
    pub folded: bool,
}

/// The record of the pending raises cannot be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PendingUnreadable;

/// The door's durable record of the pending raises: written BEFORE a caller is told "not yet", read first when the door starts.
pub trait PendingStore: Send + Sync {
    /// What was recorded; `Ok(None)` when there is no record (a fresh store).
    ///
    /// # Errors
    /// [`PendingUnreadable`]: the door then starts with a raise owed (see [`EpochRequests::with_store`]).
    fn read(&self) -> Result<Option<Pending>, PendingUnreadable>;

    /// Records `pending` durably; `false` when it could not be written.
    fn write(&self, pending: Pending) -> bool;
}

#[derive(Default)]
struct State {
    owed: bool,
    folded: bool,
    last_raise: Option<Duration>,
}

impl State {
    const fn pending(&self) -> Pending {
        Pending {
            owed: self.owed,
            folded: self.folded,
        }
    }
}

/// The port. `gap` is the shortest time between two raises that a revoke may cause.
pub struct EpochRequests<'a> {
    raiser: &'a dyn EpochRaiser,
    sink: &'a dyn EpochSink,
    audit: &'a dyn EpochAudit,
    gap: Duration,
    store: Option<&'a dyn PendingStore>,
    state: Mutex<State>,
}

impl<'a> EpochRequests<'a> {
    /// A port over the door's own raiser and sink.
    #[must_use]
    pub fn new(
        raiser: &'a dyn EpochRaiser,
        sink: &'a dyn EpochSink,
        audit: &'a dyn EpochAudit,
        gap: Duration,
    ) -> Self {
        Self {
            raiser,
            sink,
            audit,
            gap,
            store: None,
            state: Mutex::new(State::default()),
        }
    }

    /// Makes the owed and folded raises durable. The record is read now: what was pending when the door stopped is pending again. A store
    /// that has no record starts clean; a store that cannot be read starts with a raise OWED (the next `due` raises, which only tightens), so
    /// a lost record can never lose a revoke.
    #[must_use]
    pub fn with_store(mut self, store: &'a dyn PendingStore) -> Self {
        let pending = match store.read() {
            Ok(recorded) => recorded.unwrap_or_default(),
            Err(PendingUnreadable) => Pending {
                owed: true,
                folded: false,
            },
        };
        let state = self.state.get_mut().unwrap_or_else(PoisonError::into_inner);
        state.owed = pending.owed;
        state.folded = pending.folded;
        self.store = Some(store);
        self
    }

    /// Writes the pending state; `true` when there is no store to write to or the write held.
    fn keep(&self, state: &State) -> bool {
        self.store.is_none_or(|store| store.write(state.pending()))
    }

    /// Asks for a raise at `now` (the host's monotonic reading).
    ///
    /// # Errors
    /// [`NotRaised`]: the caller answers not-ok; nothing is lost (owed or folded raises are made later).
    pub fn request(&self, reason: EpochReason, now: Duration) -> Result<(), NotRaised> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let over_rate = reason == EpochReason::Revoke
            && !state.owed
            && state
                .last_raise
                .is_some_and(|last| now.saturating_sub(last) < self.gap);
        // a revoke is folded only when the fold is DURABLE: a fold that cannot be written is raised now (that only tightens)
        let folded = over_rate && {
            state.folded = true;
            self.keep(&state)
        };
        let outcome = if folded {
            Err(NotRaised::Folded)
        } else {
            self.raise(&mut state, now)
        };
        drop(state);
        self.audit.asked(reason, outcome);
        outcome
    }

    /// Makes the raise that was folded or owed, when the gap has passed (an owed raise needs no gap). Called by the host on its tick.
    ///
    /// # Errors
    /// [`NotRaised::Owed`] when the event cannot be signed.
    pub fn due(&self, now: Duration) -> Result<bool, NotRaised> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let waiting = state.owed || state.folded;
        let ripe = state.owed
            || state
                .last_raise
                .is_none_or(|last| now.saturating_sub(last) >= self.gap);
        if !waiting || !ripe {
            return Ok(false);
        }
        self.raise(&mut state, now).map(|()| true)
    }

    /// One raise: it covers every folded revoke and an owed raise too (one event, never two). WRITE AHEAD: the intent (owed) is recorded
    /// BEFORE the raiser is called and cleared after the raise held, so a kill anywhere in between leaves the raise owed after the
    /// restart: at most one raise too many, which only tightens, never a revoke lost. If the first write fails the raise is tried anyway (the
    /// safe direction) and the failure is audited; if the clearing write fails, the next start raises once more (also the safe direction).
    fn raise(&self, state: &mut State, now: Duration) -> Result<(), NotRaised> {
        state.owed = true;
        let intent_kept = self.keep(state);
        if !intent_kept {
            self.audit.store_failed();
        }
        if let Ok(event) = self.raiser.raise() {
            state.owed = false;
            state.folded = false;
            state.last_raise = Some(now);
            // a clear that cannot be written leaves "owed" on disk: one extra raise after a restart
            self.keep(state);
            self.sink.announce(&event);
            Ok(())
        } else if intent_kept {
            Err(NotRaised::Owed)
        } else {
            Err(NotRaised::Unrecorded)
        }
    }
}
