//! The door service: where the decision is made and the stamp is signed.
//!
//! * [`DoorKey`]: the private Ed25519 key, made once at install in a private folder, read back strictly (owner, mode 0600, exact size,
//!   no link followed); never printed, zeroed on drop. The public key goes to the clients through the module host.
//! * [`Minter`]: mints ONE stamp per connection, only after the [`Decider`] said yes; the life of a stamp is data, never over the
//!   ceiling the clients enforce; the rights epoch is raised in one place and announced with a signed event.
//!
//! Unix only for now: the key file rules are Unix rules (the Windows rules are a card).
//!
//! Pattern: Facade (one signing entry over the key, the counter and the decider). Deviation: none.

#![deny(missing_docs)]
#![warn(clippy::pedantic)]

#[cfg(unix)]
mod key;
#[cfg(unix)]
mod minter;
#[cfg(unix)]
mod plan_sign;
#[cfg(unix)]
mod server;

#[cfg(unix)]
pub use key::{DoorKey, KeyError};
#[cfg(unix)]
pub use minter::{DEFAULT_RUN_LIMIT, Decider, Declined, MintError, MintRequest, Minter};
#[cfg(unix)]
pub use plan_sign::{
    Approval, KeyUnavailable, PlanKey, PlanReader, PlanSigner, PlanView, SignAsk, SignAudit,
    SignReason, SignRefused, SignedPlan, StepView,
};
#[cfg(unix)]
pub use server::{Seated, Seats, serve_door};
