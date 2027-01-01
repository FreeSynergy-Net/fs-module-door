//! `SessionSeats`: the AI seat sessions of the door socket.
//!
//! Pattern: Adapter (the door's `Seats` over the `SessionBook`) with a Chain of fail-closed checks. A session belongs to the connection
//! of the door socket that said `login`; every stamp ask is judged by `SessionBook::check` NOW (live consent, epoch, switches, stop,
//! unchanged seat row). Every failure is `None` or `false`: one answer, no cause. The seat's rights come from its record (voucher,
//! actor, words), never from the caller's words.

use std::cell::RefCell;

use fs_connection_local::ConnectionFacts;
use fs_connection_local_contract::names::{HostName, ParticipantName};
use fs_connection_local_contract::{Acting, ConnectionId};
use fs_door_service::{Seated, Seats};
use fs_door_session::{Login, Parts, SessionBook};

use crate::PeerImages;

/// The sessions of the AI seats of one door.
pub struct SessionSeats<'a, I: PeerImages> {
    book: RefCell<SessionBook>,
    parts: Parts<'a>,
    images: I,
    audiences: Vec<HostName>,
}

impl<'a, I: PeerImages> SessionSeats<'a, I> {
    /// Sessions over the read-only ports of the door. `images` measures the program of a peer; `audiences` are the hosts an AI seat may
    /// ask a stamp for (data of the door's settings, the same for every seat).
    #[must_use]
    pub fn new(parts: Parts<'a>, images: I, audiences: Vec<HostName>) -> Self {
        Self {
            book: RefCell::new(SessionBook::new()),
            parts,
            images,
            audiences,
        }
    }
}

impl<I: PeerImages> Seats for SessionSeats<'_, I> {
    fn seat_of(&self, connection: &ConnectionFacts) -> Option<Seated> {
        let book = self.book.borrow();
        let session = book
            .check(&connection.connection, &connection.peer, &self.parts)
            .ok()?;
        Some(Seated {
            caller: session.actor().clone(),
            acting: Acting::Ai,
            seat: Some(session.name().clone()),
            home: None,
            audiences: self.audiences.clone(),
            principal: Some(session.voucher().clone()),
            words: Some(session.words().map(str::to_owned).collect()),
        })
    }

    fn login(&self, connection: &ConnectionFacts, seat: &ParticipantName) -> bool {
        let Some(image) = self.images.image_of(&connection.peer) else {
            return false;
        };
        let login = Login {
            connection: connection.connection,
            peer: connection.peer.clone(),
            image_path: image.path,
            name: seat.clone(),
        };
        self.book.borrow_mut().login(&login, &self.parts).is_ok()
    }

    fn end(&self, connection: &ConnectionId) {
        self.book.borrow_mut().end(connection);
    }
}
