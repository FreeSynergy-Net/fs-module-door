//! Every stamp failure gives the caller the SAME refusal; the reason is for the host's own audit line.
//!
//! Pattern: Null Object for the caller (one answer that tells nothing), a closed list of reasons for the audit. Deviation: none.

use std::fmt;

/// Why a stamp was not accepted. Never sent to the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Reason {
    /// The message carries no stamp.
    Missing,
    /// The bytes are not a canonical stamp of a version this client reads.
    Unreadable,
    /// The signature does not verify over the domain tag and the bytes.
    Signature,
    /// The stamp is for another host.
    Audience,
    /// The stamp is bound to another connection.
    Connection,
    /// The stamp is bound to another peer (user, process, process start).
    Peer,
    /// The stamp belongs to another boot, or the counter of this host has none.
    Boot,
    /// The stamp is not yet issued by the counter of this host.
    NotYetIssued,
    /// The stamp has ended.
    Expired,
    /// The stamp lives longer than the ceiling in code.
    TooLong,
    /// The principal does not fit the rules: a person acting alone must be its own principal, and a delegated stamp's principal must be the person acted for.
    Principal,
    /// The stamp was made under an older rights epoch than the one this client knows.
    Epoch,
    /// The origin of the stamp does not fit: it is `Run`, or a stamp that is not a run is not its own origin (kind and seat).
    Origin,
    /// A write was asked while this client may not write (no fresh signed epoch event).
    WritesStopped,
    /// The stamp is bound to one command (module and word) and the command of the call is another.
    Word,
    /// The caller is not the owner of this installation, or does not act as a person for themselves.
    NotOwner,
    /// The door gave no stamp for an ask: it declined, the connection broke, or the answer was not a stamp.
    Asked,
}

/// The one refusal the caller sees, whatever the [`Reason`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Refused(Reason);

impl Refused {
    pub(crate) const fn because(reason: Reason) -> Self {
        Self(reason)
    }

    /// The reason, for the host's OWN audit line only; never put it into an answer.
    #[must_use]
    pub const fn audit_reason(&self) -> Reason {
        self.0
    }
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("refused")
    }
}

// Debug must not tell the reason either: a `{:?}` in an answer would break S9.
impl fmt::Debug for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Refused")
    }
}

impl std::error::Error for Refused {}
