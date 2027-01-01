//! The three values a guard thinks in.
//!
//! Pattern: Value Object over a closed set (Kleene logic) - what a positive base or a whole guard says before the step turns it into a pass or a
//! refusal. NOT the decision `Truth` of the core (yes, no with a reason, nothing, not yet): that is what the door says OUTSIDE; inside a guard
//! "unknown" must stay a value of its own, so that `Unknown OR Yes` passes and `Unknown AND Yes` does not, and at the top only `Yes` passes.

/// What a guard (or one of its bases) says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Truth {
    /// The fact holds.
    Yes,
    /// The fact does not hold.
    No,
    /// The fact could not be decided (a missing reading): never a pass.
    Unknown,
}

impl Truth {
    /// Kleene NOT.
    #[must_use]
    pub const fn not(self) -> Self {
        match self {
            Self::Yes => Self::No,
            Self::No => Self::Yes,
            Self::Unknown => Self::Unknown,
        }
    }

    /// Kleene AND: one no wins; a yes only when both are yes; else unknown.
    #[must_use]
    pub const fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::No, _) | (_, Self::No) => Self::No,
            (Self::Yes, Self::Yes) => Self::Yes,
            _ => Self::Unknown,
        }
    }

    /// Kleene OR: one yes wins; a no only when both are no; else unknown.
    #[must_use]
    pub const fn or(self, other: Self) -> Self {
        self.not().and(other.not()).not()
    }
}
