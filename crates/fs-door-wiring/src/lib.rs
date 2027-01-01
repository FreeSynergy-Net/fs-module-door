//! The wiring of the door: where the ports of the minter meet the records and the measured process.
//!
//! * [`SeatBook`]: the real `Seats` of the door socket. It looks the measured process up in READ-ONLY seat records
//!   ([`SeatRecords`]) by uid and image and gives its [`Seated`]; no record, an unreadable record store, a record that breaks a rule
//!   (a person seat for an image that takes no person's input, an AI or machine seat without a person as principal, a person seat
//!   with a principal other than itself) gives NO seat, so no stamp. There is no default seat and no default right.
//! * [`SeatRecords`], [`ImageId`], [`SeatRecord`], [`PeerImages`]: the ports and the values. The real adapter over the store is
//!   another head; [the kit crate](https://docs.rs/fs-door-wiring-kit) holds the in-memory one for rows and is never a normal
//!   dependency.
//!
//! The door reads seats through a read-only adapter and never asks itself for a stamp (the hosts need a door stamp to start, so the
//! door cannot need one to read its own records).
//!
//! Pattern: Adapter (the `Seats` port over the records) with a Chain of fail-closed checks. Deviation: none.

#![deny(missing_docs)]
#![warn(clippy::pedantic)]

#[cfg(unix)]
mod book;
#[cfg(unix)]
mod break_glass;
#[cfg(unix)]
mod decider;
#[cfg(unix)]
mod epoch;
#[cfg(unix)]
mod epoch_request;
mod floor;
mod image;
#[cfg(unix)]
mod peer_images;
#[cfg(unix)]
mod pin_check;
#[cfg(unix)]
mod plan_key_word;
#[cfg(unix)]
mod plan_place;
#[cfg(unix)]
mod plan_reader;
#[cfg(unix)]
mod plan_words;
#[cfg(unix)]
mod prompt_approval;
mod record;
#[cfg(unix)]
mod record_file;
mod rights;
#[cfg(unix)]
mod session_seats;

#[cfg(unix)]
pub use book::SeatBook;
#[cfg(unix)]
pub use break_glass::{BreakGlassAudit, BreakGlassStop, NamedStop, StopLedger, TrustedFileNamed};
#[cfg(unix)]
pub use decider::{BootWatch, ChainDecider};
#[cfg(unix)]
pub use epoch::{EpochRaiser, EpochSink, RecordWatch, Reloaded};
#[cfg(unix)]
pub use epoch_request::{
    EpochAudit, EpochReason, EpochRequests, NotRaised, Pending, PendingStore, PendingUnreadable,
};
pub use floor::MintFloor;
pub use image::{ImageId, PeerImages};
#[cfg(unix)]
pub use peer_images::NodePeerImages;
#[cfg(unix)]
pub use pin_check::{TrustedFilePin, WallClock};
#[cfg(unix)]
pub use plan_key_word::{ConfirmCreation, CreateAudit, CreateReason, PlanKeyCreate};
#[cfg(unix)]
pub use plan_place::{PlaceRefused, PlanPlacer, SignAndPlace};
#[cfg(unix)]
pub use plan_reader::InstalledPlanReader;
#[cfg(unix)]
pub use plan_words::{CREATE_KEY, Clocks, PersonInput, PlanWords, SIGN_PLAN};
#[cfg(unix)]
pub use prompt_approval::{Input, PinCheck, PromptApproval, Sitting, TrustedSurface};
pub use record::{RecordsError, SeatClasses, SeatRecord, SeatRecords};
#[cfg(unix)]
pub use record_file::{MAX_RECORD_FILE, MAX_RECORDS, RecordFile, RecordFileRefused};
pub use rights::{MintFacts, RightsSource};
#[cfg(unix)]
pub use session_seats::SessionSeats;
