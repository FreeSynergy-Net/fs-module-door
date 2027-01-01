//! The writer side of the consents: grant, extend and withdraw, as pure rules over a port.
//!
//! Pattern: Unit of work behind ONE lock (every confirmation is serialised, so two concurrent words cannot lose a withdrawal) over two
//! ports: [`ConsentSink`] (the atomic replace of the whole file) and [`ConsentAudit`] (the door's audit record). The words that call this
//! are human-only words of the door with its one-shot confirmation (person origin, human seat, no run, no AI seat, no delegation): the
//! caller handed in here has ALREADY passed them. What is decided HERE: the caller must BE the current voucher of the seat (the owner
//! is never taken from the call), a consent never ends later than `now + ceiling` (a compiled ceiling a setting may only lower, never
//! cumulative: `extend` sets the end, it does not add), consents of a former voucher are dropped at every write, the file is bounded,
//! and a withdrawal writes the file and THEN raises the epoch of the seat, so an open session ends at its next check.

use std::sync::Mutex;
use std::time::Duration;

use fs_core_time::Utc;
use fs_core_value::{CheckedName as _, PersonRef};

use crate::consent::Consent;
use crate::consent_file::MAX_CONSENTS;
use crate::epochs::Epochs;
use crate::seats::AiSeat;

/// The longest a consent may run from its grant, whatever a setting says (30 days).
pub const CONSENT_CEILING: Duration = Duration::from_hours(30 * 24);

/// The whole file could not be replaced: the old file stays as it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SinkFailure;

/// The atomic replace of the consent file (write a new file, sync, rename over; never edited in place). The only writer is the door.
pub trait ConsentSink {
    /// Replaces the whole file with these consents.
    ///
    /// # Errors
    /// [`SinkFailure`] when the file could not be replaced; nothing changed.
    fn replace(&self, rows: &[Consent]) -> Result<(), SinkFailure>;
}

/// What happened, for the door's audit record: the seat, the owner, the end and when.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConsentEvent {
    /// `grant`, `extend` or `withdraw`.
    pub word: &'static str,
    /// The seat.
    pub seat: String,
    /// The owner (the voucher who confirmed).
    pub owner: PersonRef,
    /// The end after the word (`None` for a withdrawal).
    pub until: Option<Utc>,
    /// When it happened.
    pub at: Utc,
}

/// The door's audit record. The event is written BEFORE the file is replaced, so it records an ATTEMPT: when the replace then fails the
/// word is refused and the event stays as the record of the attempt (no outcome row is written). A word whose event cannot be written is
/// refused and changes nothing.
pub trait ConsentAudit {
    /// Writes the event; `false` when it could not be written.
    fn record(&self, event: &ConsentEvent) -> bool;
}

/// A word was refused. The reason is for the audit and the person at the door, never for an AI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConsentRefused {
    /// What is wrong.
    pub reason: &'static str,
}

const fn no(reason: &'static str) -> ConsentRefused {
    ConsentRefused { reason }
}

/// The consents, held for writing behind one lock.
pub struct ConsentBook<'a> {
    rows: Mutex<Vec<Consent>>,
    sink: &'a dyn ConsentSink,
    audit: &'a dyn ConsentAudit,
    ceiling: Duration,
}

impl<'a> ConsentBook<'a> {
    /// A book over the rows read from the file. `ceiling` is lowered to [`CONSENT_CEILING`] when it is above it.
    #[must_use]
    pub fn new(
        rows: Vec<Consent>,
        sink: &'a dyn ConsentSink,
        audit: &'a dyn ConsentAudit,
        ceiling: Duration,
    ) -> Self {
        Self {
            rows: Mutex::new(rows),
            sink,
            audit,
            ceiling: ceiling.min(CONSENT_CEILING),
        }
    }

    /// Grants (or replaces) the consent of `seat` until `until`.
    ///
    /// # Errors
    /// [`ConsentRefused`]: the caller is not the voucher of the seat, the end is not after now or is past the ceiling, the file is full,
    /// the audit or the file could not be written.
    pub fn grant(
        &self,
        caller: &PersonRef,
        seat: &AiSeat,
        until: Utc,
        now: Utc,
        keep: &dyn Fn(&Consent) -> bool,
    ) -> Result<(), ConsentRefused> {
        self.put("grant", caller, seat, until, now, keep, false)
    }

    /// Extends the live consent of `seat`: the end is SET to `until` (never added), within `now + ceiling`.
    ///
    /// # Errors
    /// As [`ConsentBook::grant`], and no live consent to extend.
    pub fn extend(
        &self,
        caller: &PersonRef,
        seat: &AiSeat,
        until: Utc,
        now: Utc,
        keep: &dyn Fn(&Consent) -> bool,
    ) -> Result<(), ConsentRefused> {
        self.put("extend", caller, seat, until, now, keep, true)
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "one private step behind two public words"
    )]
    fn put(
        &self,
        word: &'static str,
        caller: &PersonRef,
        seat: &AiSeat,
        until: Utc,
        now: Utc,
        keep: &dyn Fn(&Consent) -> bool,
        needs_live: bool,
    ) -> Result<(), ConsentRefused> {
        if caller != &seat.voucher {
            return Err(no("the caller is not the voucher of the seat"));
        }
        let latest = now
            .millis()
            .saturating_add(i64::try_from(self.ceiling.as_millis()).unwrap_or(i64::MAX));
        if until <= now || until.millis() > latest {
            return Err(no("the end is not after now or is past the ceiling"));
        }
        let mut rows = self.rows.lock().map_err(|_| no("the book is unusable"))?;
        let mut next: Vec<Consent> = rows.iter().filter(|c| keep(c)).cloned().collect();
        let live = next.iter().any(|c| c.seat == seat.name && c.until > now);
        if needs_live && !live {
            return Err(no("there is no live consent to extend"));
        }
        next.retain(|c| c.seat != seat.name);
        if next.len() >= MAX_CONSENTS {
            return Err(no("more consents than the file may hold"));
        }
        next.push(Consent {
            seat: seat.name.clone(),
            owner: seat.voucher.clone(),
            until,
        });
        self.commit(&mut rows, next, word, seat, Some(until), now)
    }

    /// Withdraws the consent of `seat` and raises its epoch, so an open session ends at the next check.
    ///
    /// # Errors
    /// [`ConsentRefused`]: the caller is not the voucher, the audit or the file could not be written, or the epoch could not be raised
    /// (the consent IS withdrawn then; the raise is owed and the door closes the seat until it is done).
    pub fn withdraw(
        &self,
        caller: &PersonRef,
        seat: &AiSeat,
        now: Utc,
        epochs: &Epochs<'_>,
        keep: &dyn Fn(&Consent) -> bool,
    ) -> Result<(), ConsentRefused> {
        if caller != &seat.voucher {
            return Err(no("the caller is not the voucher of the seat"));
        }
        let mut rows = self.rows.lock().map_err(|_| no("the book is unusable"))?;
        let next: Vec<Consent> = rows
            .iter()
            .filter(|c| keep(c) && c.seat != seat.name)
            .cloned()
            .collect();
        self.commit(&mut rows, next, "withdraw", seat, None, now)?;
        epochs
            .raise(&seat.name)
            .map(|_| ())
            .map_err(|_| no("withdrawn, but the epoch could not be raised: the raise is owed"))
    }

    fn commit(
        &self,
        rows: &mut Vec<Consent>,
        next: Vec<Consent>,
        word: &'static str,
        seat: &AiSeat,
        until: Option<Utc>,
        now: Utc,
    ) -> Result<(), ConsentRefused> {
        let event = ConsentEvent {
            word,
            seat: seat.name.as_str().to_owned(),
            owner: seat.voucher.clone(),
            until,
            at: now,
        };
        if !self.audit.record(&event) {
            return Err(no("the audit record could not be written"));
        }
        self.sink
            .replace(&next)
            .map_err(|_| no("the file could not be replaced"))?;
        *rows = next;
        Ok(())
    }

    /// The consents as they are held now (what the file holds).
    #[must_use]
    pub fn rows(&self) -> Vec<Consent> {
        self.rows.lock().map(|r| r.clone()).unwrap_or_default()
    }
}
