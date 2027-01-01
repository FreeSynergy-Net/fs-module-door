//! The session step of the door: who is logged in, for how long, and the one word a caller without a session hears.
//!
//! * [`SessionBook`]: the sessions the door holds, IN MEMORY ONLY, each bound to its connection and the peer facts the host measured.
//!   [`SessionBook::login`] opens one (AI seats only: there is no way to ask for a person's session here, and no way to widen one);
//!   [`SessionBook::check`] runs on EVERY call and answers the same [`LoginNeeded`] for every failure.
//! * [`AiSeats`]: the registered AI seats, read-only (registering, widening and re-vouching are human-only words of their own).
//! * [`Consents`]: the owner's consent for a seat (read live): a registered seat without a live consent of its voucher is not enrolled.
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
mod consent;
mod consent_book;
mod consent_file;
mod epoch_files;
mod epochs;
mod profiles;
mod public;
mod refusal;
mod seat_file;
mod seats;
mod switches;

pub use book::{
    AI_CEILING, Lifetime, Login, MAX_SESSIONS, MAX_SESSIONS_PER_SEAT, Parts, Session, SessionBook,
};
pub use consent::{Consent, Consents, ConsentsFailure, WallClock};
pub use consent_book::{
    CONSENT_CEILING, ConsentAudit, ConsentBook, ConsentEvent, ConsentRefused, ConsentSink,
    SinkFailure,
};
pub use consent_file::{
    CONSENT_FORMAT, ConsentFile, ConsentFileRefused, MAX_CONSENT_FILE, MAX_CONSENTS,
};
pub use epoch_files::KeyFileEpochs;
pub use epochs::{EpochStore, Epochs, StoreFailure};
pub use public::{PublicRefused, PublicWords};
pub use refusal::{LOGIN_NEEDED, LoginNeeded};
pub use seat_file::{MAX_SEAT_FILE, MAX_SEATS, SeatFile, SeatFileRefused};
pub use seats::{AiSeat, AiSeats, SeatsFailure};
pub use switches::{Switches, SwitchesFailure};

#[cfg(all(test, unix))]
mod profile_tests;
#[cfg(all(test, unix))]
mod seat_file_tests;
#[cfg(all(test, unix))]
mod tests;
