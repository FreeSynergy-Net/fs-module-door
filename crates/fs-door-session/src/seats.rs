//! The registered AI seats, read-only.
//!
//! Pattern: Repository (read-only). Whoever WRITES a seat registers, widens or re-vouches it: those are human-only words with the
//! door's one-shot confirmation and are not in this crate. There is no record of a person here: a session of this crate is an AI seat.

use fs_connection_local_contract::names::ParticipantName;
use fs_core_os::UserId;
use fs_core_value::{PersonRef, Reference};

/// What the door knows about one AI seat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AiSeat {
    /// The name of the seat (`--as <name>`).
    pub name: ParticipantName,
    /// The Unix user the program runs as (the number of the seat file; compared with the peer through [`AiSeat::is_user`]).
    pub uid: u32,
    /// The canonical path of the program the seat is bound to (the image the door measured).
    pub image_path: String,
    /// The actor of the seat: the reference its stamps carry as caller (the ai-seat record of the person module). Written only by the
    /// human-only register word, never by a client; distinct from the voucher and from every other seat's actor.
    pub actor: Reference,
    /// The person who registered the seat and answers for it: the voucher.
    pub voucher: PersonRef,
    /// The words the seat's profile grants (command keys, data of the shipped profile).
    pub words: Vec<String>,
}

impl AiSeat {
    /// Whether `user` is the user this seat is for (the peer user of the contract is opaque: the seat's Unix number is turned into the
    /// same kind of value and compared by equality).
    #[must_use]
    pub fn is_user(&self, user: &UserId) -> bool {
        #[cfg(unix)]
        {
            UserId::from_unix_uid(self.uid) == *user
        }
        // A seat file names Unix users: on a family without them no peer is the user of a seat (fail closed).
        #[cfg(not(unix))]
        {
            let _ = user;
            false
        }
    }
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
    fn seat(&self, user: &UserId, name: &ParticipantName) -> Result<Option<AiSeat>, SeatsFailure>;

    /// The names of the seats a person vouches for.
    ///
    /// # Errors
    /// [`SeatsFailure`] when the store cannot be read.
    fn vouched_by(&self, voucher: &PersonRef) -> Result<Vec<ParticipantName>, SeatsFailure>;
}
