//! `OwnerRule`: the one question "is the caller of this stamp the owner of this installation?".
//!
//! Pattern: Specification (one named rule over a verified stamp). The owner is a fact the host is given (the person of the
//! installation); the rule never reads it from the message. Only a PERSON acting for themselves passes: an AI, a machine or a run
//! with the owner as caller, and a stamp that acts on behalf of someone, are refused.

use fs_connection_local_contract::Acting;
use fs_core_value::Reference;

use crate::{Reason, Refused, Verified};

/// The owner-only rule of a host.
#[derive(Clone, Debug)]
pub struct OwnerRule {
    owner: Reference,
}

impl OwnerRule {
    /// The rule for this owner.
    #[must_use]
    pub const fn new(owner: Reference) -> Self {
        Self { owner }
    }

    /// Passes only the owner, acting as a person and not on behalf of anyone else.
    ///
    /// # Errors
    /// [`Refused`] (always the same text); the cause is [`Reason::NotOwner`] in the audit.
    pub fn check(&self, call: &Verified) -> Result<(), Refused> {
        let stamp = call.stamp();
        let me = stamp.acting() == Acting::Person
            && stamp.delegated().is_none()
            && *stamp.caller() == self.owner;
        if me {
            Ok(())
        } else {
            Err(Refused::because(Reason::NotOwner))
        }
    }
}
