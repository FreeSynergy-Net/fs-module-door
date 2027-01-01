//! The seat records and the port that reads them.
//!
//! Pattern: Repository (read-only). Whoever WRITES a record grants a stamp identity: writing is a human-only word of its own, not here.

use fs_connection_local_contract::Acting;
use fs_connection_local_contract::names::{HostName, ParticipantName};
use fs_core_value::{PersonRef, Reference};

use crate::ImageId;
use fs_core_os::UserId;

/// What the door knows about one program of one user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeatRecord {
    /// The user the program runs as.
    pub uid: u32,
    /// The program.
    pub image: ImageId,
    /// The actor the program is: the reference the stamps will carry as caller.
    pub caller: Reference,
    /// In which way it acts.
    pub acting: Acting,
    /// Its seat name.
    pub seat: Option<ParticipantName>,
    /// Its home.
    pub home: Option<Reference>,
    /// The person it answers to (required for every acting but `Person`).
    pub principal: Option<PersonRef>,
    /// The hosts this seat may ask a stamp for; anything else is refused before the guard. Empty = none.
    pub audiences: Vec<HostName>,
}

/// The record store could not be read: every mint declines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordsError;

impl SeatRecord {
    /// Whether `user` is the user this record is for (the peer user of the contract is opaque: the Unix number of the record is turned into
    /// the same kind of value and compared by equality).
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

/// The seat records, READ-ONLY. An adapter that reads the store is a later head; the in-memory one is in the kit crate.
pub trait SeatRecords {
    /// The record of this program of this user.
    ///
    /// # Errors
    /// [`RecordsError`] when the store cannot be read.
    fn record_of(&self, user: &UserId, image: &ImageId)
    -> Result<Option<SeatRecord>, RecordsError>;

    /// The hosts the seat of this program of this user may ask a stamp for; `None` when there is no such record.
    ///
    /// # Errors
    /// [`RecordsError`] when the store cannot be read.
    fn audiences_of(
        &self,
        user: &UserId,
        image: &ImageId,
    ) -> Result<Option<Vec<HostName>>, RecordsError> {
        Ok(self.record_of(user, image)?.map(|record| record.audiences))
    }

    /// Whether this program takes a person's real input (the compositor and the starter it launches): only such a program may hold a
    /// `Person` seat.
    ///
    /// # Errors
    /// [`RecordsError`] when the store cannot be read.
    fn takes_person_input(&self, image: &ImageId) -> Result<bool, RecordsError>;
}

/// The kind of a seat by its actor reference, READ-ONLY: a host that must refuse a seat of the wrong kind at a write (a workflow step
/// may only name a MACHINE seat) asks here, never the body of the call. Only the door's own seat records answer.
pub trait SeatClasses {
    /// In which way the seat whose actor is `caller` acts; `None` when no record names this actor (the host refuses what it cannot
    /// classify).
    ///
    /// # Errors
    /// [`RecordsError`] when the store cannot be read.
    fn acting_of(&self, caller: &Reference) -> Result<Option<Acting>, RecordsError>;
}
