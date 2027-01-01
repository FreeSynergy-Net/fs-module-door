//! One epoch per seat, stored and only rising.
//!
//! Pattern: Memento over a port. The store keeps the number across restarts of the door; [`Epochs`] only ever writes a HIGHER number
//! than it read, and writes before it answers, so a change that was not written did not happen. A session carries the epoch of its
//! login: when the seat's epoch moved (a change of the seat, its profile, the switches or its voucher), the session is stale.

use fs_connection_local_contract::names::ParticipantName;
use fs_core_value::PersonRef;

use crate::seats::{AiSeats, SeatsFailure};

/// The epoch store could not be read or written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoreFailure;

/// The stored epochs (an adapter over the door's private store is a later head; the rows use an in-memory one).
pub trait EpochStore {
    /// The epoch of a seat (0 for a seat that never had one).
    ///
    /// # Errors
    /// [`StoreFailure`] when it cannot be read.
    fn read(&self, seat: &ParticipantName) -> Result<u64, StoreFailure>;

    /// Stores the epoch of a seat; the caller guarantees it is higher than the stored one.
    ///
    /// # Errors
    /// [`StoreFailure`] when it cannot be written.
    fn write(&self, seat: &ParticipantName, epoch: u64) -> Result<(), StoreFailure>;
}

/// The epochs of the seats over a store.
pub struct Epochs<'a> {
    store: &'a dyn EpochStore,
}

impl<'a> Epochs<'a> {
    /// The epochs over a store.
    #[must_use]
    pub fn new(store: &'a dyn EpochStore) -> Self {
        Self { store }
    }

    /// The current epoch of a seat.
    ///
    /// # Errors
    /// [`StoreFailure`] when the store cannot be read.
    pub fn current(&self, seat: &ParticipantName) -> Result<u64, StoreFailure> {
        self.store.read(seat)
    }

    /// Raises the epoch of a seat by one and stores it BEFORE returning it.
    ///
    /// # Errors
    /// [`StoreFailure`] when the store cannot be read or written, or the number would not fit (then nothing changed).
    pub fn raise(&self, seat: &ParticipantName) -> Result<u64, StoreFailure> {
        let next = self.store.read(seat)?.checked_add(1).ok_or(StoreFailure)?;
        self.store.write(seat, next)?;
        Ok(next)
    }

    /// A change of a voucher person raises the epoch of EVERY seat the person vouches for; the first failure stops with an error and
    /// the caller treats the change as not made (fail closed: the sessions of the seats raised so far are already stale).
    ///
    /// # Errors
    /// [`StoreFailure`] when the seats or the store cannot be read, or an epoch cannot be written.
    pub fn raise_vouched(
        &self,
        seats: &dyn AiSeats,
        voucher: &PersonRef,
    ) -> Result<usize, StoreFailure> {
        let names = seats
            .vouched_by(voucher)
            .map_err(|SeatsFailure| StoreFailure)?;
        for name in &names {
            self.raise(name)?;
        }
        Ok(names.len())
    }
}
