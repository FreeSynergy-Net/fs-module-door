//! `VerifiedFile`: the proof that a staged file was verified.
//!
//! Pattern: Value object with a private constructor (a typestate proof): the next step of the installer takes a `VerifiedFile`, so a
//! file that was not verified cannot reach it. It holds the SAME handle that was hashed.

use crate::Role;

/// A staged file whose detached signature held. Only [`verify_detached`](crate::verify_detached) makes one.
///
/// The proof binds the bytes AS THEY WERE WHEN THEY WERE HASHED; the handle it hands on is the live file, so the staging folder must be
/// owner-only (a later change by the same user is the same-user limit; sealing the bytes is a card).
#[derive(Debug)]
pub struct VerifiedFile<R> {
    reader: R,
    length: u64,
    digest: [u8; 32],
    fingerprint: String,
    role: Role,
}

impl<R> VerifiedFile<R> {
    pub(crate) const fn new(
        reader: R,
        length: u64,
        digest: [u8; 32],
        fingerprint: String,
        role: Role,
    ) -> Self {
        Self {
            reader,
            length,
            digest,
            fingerprint,
            role,
        }
    }

    /// The number of bytes that were hashed.
    #[must_use]
    pub const fn length(&self) -> u64 {
        self.length
    }

    /// The SHA-256 of exactly the bytes that were hashed for the signature (the bytes the signature binds).
    #[must_use]
    pub const fn digest(&self) -> &[u8; 32] {
        &self.digest
    }

    /// The fingerprint of the key that signed (lower-case hex).
    #[must_use]
    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    /// The role the key was verified for.
    #[must_use]
    pub const fn role(&self) -> Role {
        self.role
    }

    /// The handle, positioned at the start, to read the file that was hashed.
    #[must_use]
    pub fn into_reader(self) -> R {
        self.reader
    }
}
