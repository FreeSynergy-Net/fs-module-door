//! The layer-0 door client: what every host runs to check the door stamp of each message locally.
//!
//! * [`DoorClient`]: verifies a [`Signed`] stamp for ONE connection of THIS host: the signature (Ed25519, public key pinned for the
//!   boot) before anything is read, the audience, the connection and the peer against the host's OWN socket, the boot id and the short
//!   life on the boot-time counter (15 minutes ceiling in code), and the rights epoch.
//! * [`DoorClient::hear_epoch`]: a rights change raises one epoch and the door announces it with a signed [`SignedEpoch`]; a stamp made
//!   under an older epoch is not used, and a client that heard nothing for longer than the ceiling refuses writes.
//! * [`Refused`]: every failure is the same refusal; the [`Reason`] goes only into the host's own audit line.
//! * [`TicksSource`] (from `fs-core-time`, implemented by `fs-core-os`): the boot-time counter the deadlines run on, one `read` gives the boot id and the ticks together; never wall time.
//!
//! Signing and the canonical stamp bytes are not here: the door SERVICE signs, `fs-connection-local-contract` encodes the stamp.
//!
//! Pattern: Guard (a checked value, [`Verified`], cannot be made any other way). Deviation: none.

#![deny(missing_docs)]
#![warn(clippy::pedantic)]

mod ask;
mod client;
mod epoch;
mod host;
mod owner;
mod refusal;
mod seat_link;
mod stamper;

pub use ask::{Ask, RunOf, request_stamp};
pub use client::{DoorClient, LIFE_CEILING, Parent, Verified, WriteGrant};
pub use epoch::{EPOCH_DOMAIN_TAG, EpochView, SignedEpoch, epoch_bytes};
pub use host::serve_host;
pub use owner::OwnerRule;
pub use refusal::{Reason, Refused};
pub use seat_link::{SeatLink, SeatLogin};
pub use stamper::DoorStamper;
