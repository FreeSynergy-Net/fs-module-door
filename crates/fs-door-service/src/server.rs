//! The door's own socket: a process asks for a stamp for a connection it holds to another host.
//!
//! Pattern: Adapter (the connector's serve loop in front of the minter) over a Strategy (`Seats`: who a measured process is). What the
//! door asks the minter for comes from its OWN measurement of the asking socket: the peer facts are the ones the connector measured at
//! accept, the caller, acting, seat and home are those of that peer's seat. The body of the ask only names WHAT the stamp is for:
//! the host (audience), the id that host gave the connection, and a person to act for. The host then checks those claims against its
//! own socket (S3), so a lie in the body gives a stamp that no host accepts.

use fs_connection_local::{Answer, Checker, ConnectionFacts, Handler, Message, Signed};
use fs_connection_local_contract::Acting;
use fs_connection_local_contract::ConnectionId;
use fs_connection_local_contract::names::{HostName, ParticipantName};
use fs_core_value::{PersonRef, Reference};
use fs_door_client::{Ask, SeatLogin};

use crate::{Decider, MintRequest, Minter};

/// What the door knows about a process it measured: who it is.
#[derive(Clone, Debug)]
pub struct Seated {
    /// The actor.
    pub caller: Reference,
    /// In which way it acts.
    pub acting: Acting,
    /// Its seat, when it holds one.
    pub seat: Option<ParticipantName>,
    /// Its home.
    pub home: Option<Reference>,
    /// The hosts its record allows a stamp for (from the same record as the seat).
    pub audiences: Vec<HostName>,
    /// The person this actor answers to, from the door's own record of the seat or session (who gave the command or is
    /// accountable); `None` when the door has no such record. A person acting alone needs none.
    pub principal: Option<PersonRef>,
    /// The command words the session of this seat may ask a stamp for; `None` for a seat without a session (the record of a program
    /// names no words). A stamp ask for a word outside a `Some` list is refused before anything is signed.
    pub words: Option<Vec<String>>,
}

/// Which seat a measured process holds. A process the door does not know has none: it gets no stamp.
pub trait Seats {
    /// The seat of the measured peer on this connection of the door socket, or `None`. The facts carry the id of the connection, so a
    /// session can belong to the connection and to nothing else.
    fn seat_of(&self, connection: &ConnectionFacts) -> Option<Seated>;

    /// Opens the session of the AI seat of this name on this connection. `false` for every cause (fail closed, one answer); the
    /// default is `false`: a door without sessions has no AI login.
    fn login(&self, connection: &ConnectionFacts, seat: &ParticipantName) -> bool {
        let _ = (connection, seat);
        false
    }

    /// The connection ended: its session ends with it. The default has nothing to end.
    fn end(&self, connection: &ConnectionId) {
        let _ = connection;
    }
}

/// The checker of the door socket: a stamp is what the asker WANTS here, so nothing is checked on the way in; the call is an ask and
/// carries what the connector measured at accept.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Asking;

/// What the handler of the door socket sees: the measured facts of the connection.
#[derive(Clone, Debug)]
pub(crate) struct Asker(pub ConnectionFacts);

impl Checker for Asking {
    type Verified = Asker;
    type Reason = std::convert::Infallible;

    fn check(
        &self,
        facts: &ConnectionFacts,
        _signed: Option<&Signed>,
    ) -> Result<Asker, Self::Reason> {
        Ok(Asker(facts.clone()))
    }
}

/// The handler of the door socket: asks the seats, then the decider, then signs. Private: the only way to serve the door socket is
/// [`serve_door`], so the pass-everything checker of this socket cannot be wired into a host.
struct DoorHandler<'a, S: Seats, D: Decider> {
    minter: &'a Minter,
    seats: &'a S,
    decider: &'a D,
}

impl<S: Seats, D: Decider> Handler<Asker> for DoorHandler<'_, S, D> {
    fn handle(&self, asker: &Asker, body: &[u8]) -> Answer {
        if let Some(login) = SeatLogin::from_bytes(body) {
            return if self.seats.login(&asker.0, &login.seat) {
                Answer::Body(
                    Message {
                        stamp: None,
                        body: Vec::new(),
                    }
                    .to_bytes(),
                )
            } else {
                Answer::Refused("login-needed")
            };
        }
        let Some(ask) = Ask::from_bytes(body) else {
            return Answer::Refused("ask-unreadable");
        };
        let Some(seated) = self.seats.seat_of(&asker.0) else {
            return Answer::Refused("peer-unknown");
        };
        // A session seat may ask only for the words of its profile. An AI seat with NO word list is a seat nobody limited: it gets
        // nothing (fail closed), never every word.
        let word_ok = match &seated.words {
            Some(words) => ask
                .word
                .as_ref()
                .is_some_and(|word| words.contains(&word.canonical())),
            None => seated.acting != Acting::Ai,
        };
        if !word_ok {
            return Answer::Refused("word-refused");
        }
        let request = MintRequest {
            caller: seated.caller,
            acting: seated.acting,
            seat: seated.seat,
            delegated: ask.delegated,
            audience: ask.audience,
            audiences: seated.audiences,
            home: seated.home,
            principal: seated.principal,
            peer: asker.0.peer.clone(),
            connection: ask.connection,
            word: ask.word,
            program: None,
        };
        let minted = match &ask.run {
            None => self.minter.mint(&request, self.decider),
            Some(run) => {
                let request = MintRequest {
                    caller: run.run.clone(),
                    ..request
                };
                self.minter.mint_run(&request, run.parent(), self.decider)
            }
        };
        match minted {
            Ok(signed) => Answer::Body(
                Message {
                    stamp: Some(signed),
                    body: Vec::new(),
                }
                .to_bytes(),
            ),
            Err(crate::MintError::Declined(declined)) => Answer::Refused(declined.0),
            Err(_) => Answer::Refused("mint-failed"),
        }
    }
}

/// Serves one accepted connection of the door socket until the peer closes it: every ask gets a stamp bound to what the door
/// measured, or the one refusal.
///
/// # Errors
/// The frame error that ended the connection (a clean close is `Ok`).
pub fn serve_door<St, Se, De>(
    stream: &mut St,
    accepted: &fs_connection_local::Accepted,
    minter: &Minter,
    seats: &Se,
    decider: &De,
    audit: &dyn fs_connection_local::Audit,
) -> Result<(), fs_connection_local::frame::FrameError>
where
    St: std::io::Read + std::io::Write,
    Se: Seats,
    De: Decider,
{
    let handler = DoorHandler {
        minter,
        seats,
        decider,
    };
    let served = fs_connection_local::serve(stream, accepted, &Asking, &handler, audit);
    // The session lives only as long as the connection: it ends on a clean close and on a broken one alike.
    seats.end(&accepted.facts().connection);
    served
}
