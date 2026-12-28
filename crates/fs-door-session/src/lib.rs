//! The session step of the door: who is logged in, for how long, and the one word a caller without a session hears.
//!
//! * [`SessionBook`]: the sessions the door holds, IN MEMORY ONLY, each bound to its connection and the peer facts the host measured.
//!   [`SessionBook::login`] opens one (AI seats only: there is no way to ask for a person's session here, and no way to widen one);
//!   [`SessionBook::check`] runs on EVERY call and answers the same [`LoginNeeded`] for every failure.
//! * [`AiSeats`]: the registered AI seats, read-only (registering, widening and re-vouching are human-only words of their own).
//! * [`Epochs`] over the port [`EpochStore`]: one epoch per seat, stored and only rising; a change raises it, a change of a voucher
//!   raises every seat the person vouches for ([`Epochs::raise_vouched`]).
//! * [`Switches`]: `fs.mcp.enabled` and "STOP AI", read LIVE at every login and every check.
//! * [`PublicWords`]: the words that answer without a session: declared public by the sheet AND on the door's allow list.
//!
//! Pattern: Chain of fail-closed checks behind one Null answer (`LoginNeeded` carries no reason); Repository ports read-only.
//! Deviation: none. The session handle is never given out: the key of a session is the connection, so no copy of it exists.

#![deny(missing_docs)]
#![warn(clippy::pedantic)]

mod book;
mod epoch_files;
mod epochs;
mod public;
mod refusal;
mod seat_file;
mod seats;
mod switches;

pub use book::{
    AI_CEILING, Lifetime, Login, MAX_SESSIONS, MAX_SESSIONS_PER_SEAT, Parts, Session, SessionBook,
};
pub use epoch_files::KeyFileEpochs;
pub use epochs::{EpochStore, Epochs, StoreFailure};
pub use public::{PublicRefused, PublicWords};
pub use refusal::{LOGIN_NEEDED, LoginNeeded};
pub use seat_file::{MAX_SEAT_FILE, MAX_SEATS, SeatFile, SeatFileRefused};
pub use seats::{AiSeat, AiSeats, SeatsFailure};
pub use switches::{Switches, SwitchesFailure};

#[cfg(test)]
mod seat_file_tests;
#[cfg(test)]
mod tests;
