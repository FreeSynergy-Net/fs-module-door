//! The revision of the guard store.
//!
//! Pattern: Value Object - the number of the state of the bound guard set; 0 is the store that never had a guard (the mark of a first start),
//! which the revision of an object (it starts at 1) has no use for.

/// The revision of the bound guard set as the registry reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GuardRevision(u64);

impl GuardRevision {
    /// The revision `number` (0 = never had a guard).
    #[must_use]
    pub const fn new(number: u64) -> Self {
        Self(number)
    }

    /// The number.
    #[must_use]
    pub const fn number(self) -> u64 {
        self.0
    }
}
