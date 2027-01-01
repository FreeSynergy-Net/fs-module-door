//! The one refusal of this crate and the reason that only the audit reads.
//!
//! Pattern: Value object. Whatever is wrong (a bad signature, an unknown key, a hostile packet, a stalled read) the caller sees ONE
//! text; the reason goes to the audit of the caller.

use std::fmt;

/// Why a file was refused. Only for the audit; never shown to the asker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// No key file, or it is not root-owned, not read-only, or not on a trusted path: no keys.
    NoKeys,
    /// The key file does not read.
    KeyFile,
    /// The clock is behind the latest time the key file has seen (a rolled-back clock).
    ClockBehind,
    /// The signature is larger than the bound, empty, or not exactly one signature packet.
    SignatureShape,
    /// The signature is not of the binary type, or has an unknown critical subpacket.
    SignatureKind,
    /// The hash or the key algorithm is under the floor (MD5, SHA-1, DSA, RSA under 3072 bits, unknown).
    Floor,
    /// No listed key made this signature.
    UnknownKey,
    /// The key is on the revoked list.
    Revoked,
    /// The key is for another role.
    Role,
    /// The signature was made outside the validity window of the key.
    Window,
    /// The content is larger than the bound.
    TooLarge,
    /// The read of the content failed or ran out of time.
    Read,
    /// The signature does not match the content.
    Signature,
    /// The foreign crate could not parse the bytes: refused, never trusted.
    Parser,
    /// The foreign crate PANICKED: refused, never trusted; this is a defect to report upstream, so the audit tells it apart.
    Panic,
    /// The digest of the signed plan is not the plan id that was asked for (or the plan is not a TOML file of the expected format).
    PlanId,
    /// The plan is larger than the plan bound.
    PlanTooBig,
    /// The bytes read for the plan are not the bytes that were hashed (the file changed in between).
    PlanChanged,
}

/// The one refusal.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Refused(Reason);

impl Refused {
    pub(crate) const fn because(reason: Reason) -> Self {
        Self(reason)
    }

    /// The reason, for the audit only.
    #[must_use]
    pub const fn audit_reason(&self) -> Reason {
        self.0
    }
}

impl fmt::Debug for Refused {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("Refused")
    }
}

impl fmt::Display for Refused {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("the file is not accepted")
    }
}

impl std::error::Error for Refused {}
