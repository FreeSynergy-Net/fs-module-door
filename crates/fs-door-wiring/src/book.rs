//! `SeatBook`: the real `Seats` of the door socket.
//!
//! Pattern: Adapter with a Chain of fail-closed checks. Every failure is `None` (no seat, so no stamp); the door's handler gives the
//! one refusal and logs `peer-unknown`.

use fs_connection_local::ConnectionFacts;
use fs_connection_local_contract::Acting;
use fs_core_value::PartyKind;
use fs_door_service::{Seated, Seats};

use crate::{PeerImages, SeatRecord, SeatRecords};

/// The seats of the door: a measured process is looked up by its user and its image in read-only records.
pub struct SeatBook<R: SeatRecords, I: PeerImages> {
    records: R,
    images: I,
}

impl<R: SeatRecords, I: PeerImages> SeatBook<R, I> {
    /// A book over a record store and the measurement of the peer's image.
    #[must_use]
    pub const fn new(records: R, images: I) -> Self {
        Self { records, images }
    }
}

impl<R: SeatRecords, I: PeerImages> Seats for SeatBook<R, I> {
    fn seat_of(&self, connection: &ConnectionFacts) -> Option<Seated> {
        let peer = &connection.peer;
        let image = self.images.image_of(peer)?;
        let record = self.records.record_of(&peer.user, &image).ok()??;
        if !record.is_user(&peer.user) || record.image != image {
            return None;
        }
        // A person seat only for a program that takes a person's real input; every other program of the same user is a machine seat
        // at best, otherwise any program could pass the words that only a person may say.
        if record.acting == Acting::Person && !self.records.takes_person_input(&image).ok()? {
            return None;
        }
        seated(record)
    }
}

/// The seat of a record, when the record obeys the rules of a principal: a person is its own principal (none is named), any other
/// actor names a person.
fn seated(record: SeatRecord) -> Option<Seated> {
    let principal = match (record.acting, record.principal) {
        (Acting::Person, None) => None,
        (Acting::Ai | Acting::Machine, Some(principal)) if principal.kind == PartyKind::Person => {
            Some(principal)
        }
        _ => return None,
    };
    Some(Seated {
        caller: record.caller,
        acting: record.acting,
        seat: record.seat,
        home: record.home,
        audiences: record.audiences,
        principal,
        words: None,
    })
}
