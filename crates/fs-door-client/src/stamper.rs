//! The door's answer to the attach client's `Stamper` port: the stamp of ONE connection, asked from the door socket.
//!
//! Pattern: Adapter (the port `fs_connection_local::Stamper` of a frontend's attach client, implemented over `request_stamp` and the client
//! of the door socket). The stamp is bound to the audience and the connection id of the attach (the door's `Ask` carries no call bytes, so the
//! `body` the port hands over is not read); every refusal of the door is `None`, and the reason stays in the door's audit.

use std::io::{Read, Write};

use fs_connection_local::{Client, Signed, Stamper};
use fs_connection_local_contract::ConnectionId;
use fs_connection_local_contract::names::HostName;

use crate::{Ask, request_stamp};

/// Gets the stamp of an attach from the door socket, for a person at a human seat: no delegation, no run, no command word.
pub struct DoorStamper<S: Read + Write> {
    door: Client<S>,
    audience: HostName,
}

impl<S: Read + Write> DoorStamper<S> {
    /// A stamper over the connection `door` to the door socket, for the host named `audience`.
    #[must_use]
    pub const fn new(door: Client<S>, audience: HostName) -> Self {
        Self { door, audience }
    }
}

impl<S: Read + Write> Stamper for DoorStamper<S> {
    fn stamp(&mut self, connection: ConnectionId, _body: &[u8]) -> Option<Signed> {
        let ask = Ask {
            audience: self.audience.clone(),
            connection,
            delegated: None,
            run: None,
            word: None,
        };
        request_stamp(&mut self.door, &ask).ok()
    }
}
