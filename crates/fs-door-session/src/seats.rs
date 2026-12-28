//! The registered AI seats, read-only.
//!
//! Pattern: Repository (read-only). Whoever WRITES a seat registers, widens or re-vouches it: those are human-only words with the
//! door's one-shot confirmation and are not in this crate. There is no record of a person here: a session of this crate is an AI seat.

use fs_core_contract::names::ParticipantName;
use fs_core_value::PersonRef;

/// What the door knows about one AI seat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AiSeat {
    /// The name of the seat (`--as <name>`).
    pub name: ParticipantName,
    /// The user the program runs as.
    pub uid: u32,
    /// The canonical path of the program the seat is bound to (the image the door measured).
    pub image_path: String,
    /// The person who registered the seat and answers for it: the voucher.
    pub voucher: PersonRef,
    /// The words the seat's profile grants (command keys, data of the shipped profile).
    pub words: Vec<String>,
}

/// The seat store could not be read: every login and every check fails closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeatsFailure;

/// The AI seats, READ-ONLY.
pub trait AiSeats {
    /// The seat of this name for this user, when there is one.
    ///
    /// # Errors
    /// [`SeatsFailure`] when the store cannot be read.
    fn seat(&self, uid: u32, name: &ParticipantName) -> Result<Option<AiSeat>, SeatsFailure>;

    /// The names of the seats a person vouches for.
    ///
    /// # Errors
    /// [`SeatsFailure`] when the store cannot be read.
    fn vouched_by(&self, voucher: &PersonRef) -> Result<Vec<ParticipantName>, SeatsFailure>;
}
