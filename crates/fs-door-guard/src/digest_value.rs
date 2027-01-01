//! The SHA-256 of a text.
//!
//! Pattern: Value Object - the one digest type of this crate (the digest of the bound guard set); the SHA-256 is `sha2`.

use sha2::{Digest as _, Sha256};

/// A SHA-256 digest.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Digest([u8; 32]);

impl Digest {
    /// The digest of `bytes`.
    #[must_use]
    pub fn of(bytes: &[u8]) -> Self {
        Self(Sha256::digest(bytes).into())
    }

    /// The 32 bytes.
    #[must_use]
    pub const fn bytes(&self) -> &[u8; 32] {
        &self.0
    }
}
