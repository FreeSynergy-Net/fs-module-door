//! The client side of an AI seat session: the login word and the owned link that keeps the session open.
//!
//! Pattern: Proxy over the connector's client with RAII for the session (the session lives in the DOOR and belongs to the door-socket
//! connection; this value owns that connection, so no session bytes ever travel to the client and dropping the value ends the session).
//! Deviation: none.

use std::io::{Read, Write};

use fs_connection_local::{CallError, Client, Message, Signed};
use fs_connection_local_contract::names::ParticipantName;
use fs_core_value::CheckedName as _;

use crate::ask::{read_text, text};
use crate::{Ask, Reason, Refused, request_stamp};

/// The first byte of a login on the door socket (an ask starts with 1).
const LOGIN_VERSION: u8 = 2;

/// The login word on the wire: version byte 2 and the name of the seat (two-byte length and text). It names a seat and nothing else: the
/// door takes user, program and process from its OWN measurement of the connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeatLogin {
    /// The AI seat asked for (`--as <name>`). There is no way to ask for a person.
    pub seat: ParticipantName,
}

impl SeatLogin {
    /// The bytes of the login; `None` when the name is longer than the two-byte length says.
    #[must_use]
    pub fn to_bytes(&self) -> Option<Vec<u8>> {
        let mut out = vec![LOGIN_VERSION];
        text(&mut out, self.seat.as_str())?;
        Some(out)
    }

    /// Reads a login strictly; `None` for anything else (an ask is not a login).
    #[must_use]
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let (version, rest) = bytes.split_first()?;
        (*version == LOGIN_VERSION).then_some(())?;
        let (name, rest) = read_text(rest)?;
        rest.is_empty().then_some(())?;
        Some(Self {
            seat: ParticipantName::parse(&name).ok()?,
        })
    }
}

/// An open AI seat session: owns the connection to the door. Not `Clone`; dropping it closes the connection, and the door ends the
/// session with it.
pub struct SeatLink<S: Read + Write> {
    door: Client<S>,
}

impl<S: Read + Write> SeatLink<S> {
    /// Logs in as this seat on the connection to the door.
    ///
    /// # Errors
    /// [`Refused`] (always the same text): no session was opened, whatever the cause (the door says one thing for all of them).
    pub fn open(mut door: Client<S>, seat: &ParticipantName) -> Result<Self, Refused> {
        let no = || Refused::because(Reason::Asked);
        let body = SeatLogin { seat: seat.clone() }.to_bytes().ok_or_else(no)?;
        let answer = door.call(None, body).map_err(|error| {
            let _: CallError = error;
            no()
        })?;
        Message::from_bytes(&answer).ok_or_else(no)?;
        Ok(Self { door })
    }

    /// Asks the door for a stamp on this session. The ask must name the command word; the door refuses a word the seat's profile does
    /// not grant before it signs anything. The stamp is not checked here (the host checks it).
    ///
    /// # Errors
    /// [`Refused`] (always the same text).
    pub fn stamp(&mut self, ask: &Ask) -> Result<Signed, Refused> {
        request_stamp(&mut self.door, ask)
    }
}
