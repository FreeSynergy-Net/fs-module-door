//! The owner's consent for an AI seat.
//!
//! Pattern: Port (read-only) + Value object. A seat that is registered is still NOT enrolled until its voucher, the person who answers
//! for it, has consented. The consent names the seat, the owner and an end; it is read LIVE at every login and every check, so an
//! expired or withdrawn consent ends the access on the next call. Whoever WRITES or withdraws a consent is a human-only word with the
//! door's one-shot confirmation and is not in this crate; a withdrawal removes the record and raises the epoch of the seat
//! ([`crate::Epochs::raise`]), so a session that is open ends with it. Nothing here is a different path for our own seats: development
//! seats get a consent record like every other seat.

use fs_connection_local_contract::names::ParticipantName;
use fs_core_time::Utc;
use fs_core_value::PersonRef;

use crate::seats::AiSeat;

/// What the owner consented to: this seat may act, until this instant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Consent {
    /// The seat the consent is for.
    pub seat: ParticipantName,
    /// The person who gave it: it counts only when this is the voucher of the seat.
    pub owner: PersonRef,
    /// The first instant the consent no longer holds.
    pub until: Utc,
}

impl Consent {
    /// Whether this consent covers this seat at `now`: the same seat, given by the voucher of the seat (not by anyone else) and not ended.
    #[must_use]
    pub fn covers(&self, seat: &AiSeat, now: Utc) -> bool {
        self.seat == seat.name && self.owner == seat.voucher && now < self.until
    }
}

/// The consents could not be read: every login and every check fails closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConsentsFailure;

/// The consents of the owners, READ-ONLY.
pub trait Consents {
    /// The consent given for this seat, when there is one. It answers for the CURRENT voucher of the seat only: the store holds no
    /// consent of a former voucher, and [`Consent::covers`] compares the owner with the voucher of the seat record read at the same moment.
    ///
    /// # Errors
    /// [`ConsentsFailure`] when the store cannot be read.
    fn consent(&self, seat: &ParticipantName) -> Result<Option<Consent>, ConsentsFailure>;
}

/// The wall clock the end of a consent is read on (the boot clock does not survive a restart; a consent does). It is the system clock of
/// the door host, NEVER a time a caller names: a caller with `CAP_SYS_TIME` can turn it back, so the hard stop of a consent is its
/// withdrawal (the record removed and the epoch of the seat raised), not its end alone.
pub trait WallClock {
    /// The time now, or `None` when it cannot be read (every check then fails closed).
    fn now(&self) -> Option<Utc>;
}

/// Whether the owner's consent holds for this seat right now. Any failure is "no".
pub(crate) fn holds(consents: &dyn Consents, wall: &dyn WallClock, seat: &AiSeat) -> bool {
    let Some(now) = wall.now() else {
        return false;
    };
    matches!(consents.consent(&seat.name), Ok(Some(c)) if c.covers(seat, now))
}
