//! `DoorClient::verify`: the checks of the stamp (signature, audience, connection, peer, boot, life, rights epoch) in a fixed order.
//!
//! Pattern: Guard (`Verified` can be made only here, after every check). Deviation: none.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use ed25519_dalek::{Signature, VerifyingKey};
use fs_connection_local::{Checker, ConnectionFacts, Signed};
use fs_connection_local_contract::StampParts;
use fs_connection_local_contract::canonical::{DOMAIN_TAG, decode};
use fs_connection_local_contract::{Acting, Stamp, StampedWord};
use fs_core_value::{CheckedName, CommandWord, ModuleName, Reference};

use crate::epoch::{self, EPOCH_DOMAIN_TAG, EpochView, SignedEpoch};
use crate::{Reason, Refused};
use fs_core_time::TicksSource;

/// S5: the longest a stamp may live, in code (15 minutes). The default life is data in the door; this is only the ceiling.
pub const LIFE_CEILING: Duration = Duration::from_mins(15);

/// A stamp that passed every check. Only [`DoorClient::verify`] makes one: its fields are private, so no other code can build one
/// (the row is the `compile_fail` below; the error is E0451, a private field):
///
/// ```compile_fail,E0451
/// fn forge(stamp: fs_connection_local_contract::Stamp) -> fs_door_client::Verified {
///     fs_door_client::Verified { stamp, writes: true }
/// }
/// ```
#[derive(Clone, Debug)]
pub struct Verified {
    stamp: Stamp,
    writes: bool,
    signed: Signed,
}

impl Verified {
    /// What the door said about the caller.
    #[must_use]
    pub const fn stamp(&self) -> &Stamp {
        &self.stamp
    }

    /// The principal: the person who gave the order or is accountable for it. This is what a host stores with every change,
    /// next to the actor of [`Verified::stamp`].
    #[must_use]
    pub const fn principal(&self) -> &Reference {
        self.stamp.principal()
    }

    /// The kind of the actor that started the chain this call belongs to: the own `acting` of a call that is not a run, the kind
    /// of the first actor for a run. The AI mark and the AI ceiling read THIS, never `stamp().acting()` (a run says only `Run`).
    #[must_use]
    pub const fn origin_acting(&self) -> Acting {
        self.stamp.origin_acting()
    }

    /// The seat of the actor that started the chain, when it held one: the actor to store with a change.
    #[must_use]
    pub const fn origin_seat(
        &self,
    ) -> Option<&fs_connection_local_contract::names::ParticipantName> {
        self.stamp.origin_seat()
    }

    /// The one command the stamp is bound to, when it is bound to one (a stamp of an AI seat session).
    #[must_use]
    pub const fn bound_command(&self) -> Option<&StampedWord> {
        self.stamp.word()
    }

    /// Whether a command of `module` and `word` may run on this stamp: a stamp bound to one command serves only that command, a stamp
    /// bound to none serves any, except a chain that started with an AI, which serves none. A host asks this for EVERY command before it runs the handler.
    ///
    /// # Errors
    /// [`Refused`] (always the same text); the cause is [`Reason::Word`] in the audit.
    pub fn check_command(&self, module: &ModuleName, word: &CommandWord) -> Result<(), Refused> {
        match self.stamp.word() {
            Some(bound) if !bound.is(module, word) => Err(Refused::because(Reason::Word)),
            // An AI chain is always bound to one command: a stamp whose first actor is an AI and that names no command serves none.
            None if self.stamp.origin_acting() == Acting::Ai => Err(Refused::because(Reason::Word)),
            _ => Ok(()),
        }
    }

    /// The stamp of THIS call as the parent of a run. A host asks the door for a run stamp with this and nothing else: the signed
    /// bytes of a parent are never made by the host, so it cannot present a stamp it did not receive for the call it serves.
    #[must_use]
    pub const fn parent(&self) -> Parent<'_> {
        Parent(&self.signed)
    }

    /// The one way to a write: a [`WriteGrant`] while this client may write, otherwise the one refusal. A write word asks for the grant,
    /// so a write cannot run on a stamp that is only fit for reading.
    ///
    /// # Errors
    /// [`Refused`] (always the same text); the cause is [`Reason::WritesStopped`] in the audit.
    pub fn write(&self) -> Result<WriteGrant<'_>, Refused> {
        if self.writes {
            Ok(WriteGrant(self))
        } else {
            Err(Refused::because(Reason::WritesStopped))
        }
    }

    /// S6: whether a WRITE may pass. False when this client heard no epoch event or refresh for longer than [`LIFE_CEILING`]; reads
    /// may still pass then, for at most the ceiling.
    #[must_use]
    pub const fn writes_allowed(&self) -> bool {
        self.writes
    }
}

/// Proof that writes are open for this call: only [`Verified::write`] makes one.
#[derive(Clone, Copy, Debug)]
pub struct WriteGrant<'a>(&'a Verified);

impl WriteGrant<'_> {
    /// The verified call this grant belongs to.
    #[must_use]
    pub const fn call(&self) -> &Verified {
        self.0
    }
}

/// The door client of one host.
pub struct DoorClient {
    key: VerifyingKey,
    audience: String,
    ticks: Arc<dyn TicksSource>,
    epoch: Mutex<Option<EpochView>>,
}

impl DoorClient {
    /// A client with the door's public key (pinned for the boot, handed over by the module host at start) and the name of this host.
    #[must_use]
    pub fn new(key: VerifyingKey, audience: &str, ticks: Arc<dyn TicksSource>) -> Self {
        Self {
            key,
            audience: audience.to_owned(),
            ticks,
            epoch: Mutex::new(None),
        }
    }

    /// A door-signed epoch event (or refresh) was heard. It is believed only after the signature (own domain tag), the boot id and the
    /// freshness hold, exactly like a stamp: an unsigned or wrongly signed event changes neither the epoch nor the freshness. The
    /// epoch only moves forward; the freshness is the ISSUE time of the event, so an old event replayed later cannot keep writes open.
    ///
    /// # Errors
    /// [`Refused`] (always the same text); the cause is in [`Refused::audit_reason`].
    pub fn hear_epoch(&self, event: &SignedEpoch) -> Result<(), Refused> {
        let no = Refused::because;
        let mut message = Vec::with_capacity(EPOCH_DOMAIN_TAG.len() + event.bytes.len());
        message.extend_from_slice(EPOCH_DOMAIN_TAG.as_bytes());
        message.extend_from_slice(&event.bytes);
        self.key
            .verify_strict(&message, &Signature::from_bytes(&event.signature))
            .map_err(|_| no(Reason::Signature))?;
        let (boot, epoch, issued) = epoch::read(&event.bytes)?;
        let Some((own, now)) = self.ticks.read() else {
            return Err(no(Reason::Boot));
        };
        if boot != own {
            return Err(no(Reason::Boot));
        }
        if issued > now {
            return Err(no(Reason::NotYetIssued));
        }
        if now.elapsed().saturating_sub(issued.elapsed()) > LIFE_CEILING {
            return Err(no(Reason::Expired));
        }
        let mut view = self.epoch.lock().unwrap_or_else(PoisonError::into_inner);
        match *view {
            Some(known)
                if epoch < known.epoch || (epoch == known.epoch && issued <= known.heard) =>
            {
                Ok(())
            }
            _ => {
                *view = Some(EpochView {
                    epoch,
                    heard: issued,
                });
                Ok(())
            }
        }
    }

    /// Checks the stamp of one message of one connection.
    ///
    /// # Errors
    /// [`Refused`] (always the same text); the cause is in [`Refused::audit_reason`].
    pub fn verify(
        &self,
        facts: &ConnectionFacts,
        signed: Option<&Signed>,
    ) -> Result<Verified, Refused> {
        let no = Refused::because;
        let signed = signed.ok_or(no(Reason::Missing))?;
        // S1 first: nothing of unauthenticated bytes is read before the signature holds.
        let mut message = Vec::with_capacity(DOMAIN_TAG.len() + signed.bytes.len());
        message.extend_from_slice(DOMAIN_TAG.as_bytes());
        message.extend_from_slice(&signed.bytes);
        self.key
            .verify_strict(&message, &Signature::from_bytes(&signed.signature))
            .map_err(|_| no(Reason::Signature))?;
        let decoded = decode(&signed.bytes).map_err(|_| no(Reason::Unreadable))?;
        if decoded.audience().as_str() != self.audience {
            return Err(no(Reason::Audience));
        }
        if decoded.connection() != facts.connection {
            return Err(no(Reason::Connection));
        }
        if *decoded.peer() != facts.peer {
            return Err(no(Reason::Peer));
        }
        let Some((boot, now)) = self.ticks.read() else {
            return Err(no(Reason::Boot));
        };
        if *decoded.boot() != boot {
            return Err(no(Reason::Boot));
        }
        if decoded.issued() > now {
            return Err(no(Reason::NotYetIssued));
        }
        if decoded.expiry() <= now {
            return Err(no(Reason::Expired));
        }
        if decoded
            .expiry()
            .elapsed()
            .saturating_sub(decoded.issued().elapsed())
            > LIFE_CEILING
        {
            return Err(no(Reason::TooLong));
        }
        if !principal_fits(&decoded) {
            return Err(no(Reason::Principal));
        }
        if !origin_fits(&decoded) {
            return Err(no(Reason::Origin));
        }
        let view = *self.epoch.lock().unwrap_or_else(PoisonError::into_inner);
        if view.is_some_and(|v| decoded.rights_epoch() < v.epoch) {
            return Err(no(Reason::Epoch));
        }
        let fresh =
            view.is_some_and(|v| now.elapsed().saturating_sub(v.heard.elapsed()) <= LIFE_CEILING);
        let mut parts: StampParts = decoded.parts().clone();
        parts.protected = signed.signature.to_vec();
        Ok(Verified {
            stamp: Stamp::from_parts(parts),
            writes: fresh,
            signed: signed.clone(),
        })
    }
}

/// The parent of a run: the signed stamp of ONE verified call. Only [`Verified::parent`] makes one, so a host cannot build it from
/// raw bytes or from a stamp it did not receive for the call it serves.
#[derive(Clone, Copy, Debug)]
pub struct Parent<'a>(&'a Signed);

impl Parent<'_> {
    pub(crate) fn signed(self) -> Signed {
        self.0.clone()
    }
}

/// The rules of the origin, fail closed. The client sees ONE stamp, so it checks only what that stamp can show: the origin is never
/// a run, and a stamp that is not a run is its own origin (kind and seat). That a run copied the origin of ITS parent is the door's row.
fn origin_fits(stamp: &Stamp) -> bool {
    stamp.origin_acting() != Acting::Run
        && (stamp.acting() == Acting::Run
            || (stamp.origin_acting() == stamp.acting() && stamp.origin_seat() == stamp.seat()))
}

/// The rules of the principal, fail closed: a person acting alone is its own principal, any other actor is never its own, and a
/// delegated stamp's principal is the person it acts for.
fn principal_fits(stamp: &Stamp) -> bool {
    // A person is its own principal; any other actor (an AI, a machine, a run) is never its own: its principal is a person.
    if (stamp.acting() == Acting::Person) != (stamp.principal() == stamp.caller()) {
        return false;
    }
    stamp
        .delegated()
        .is_none_or(|person| person == stamp.principal())
}

impl Checker for DoorClient {
    type Verified = Verified;
    type Reason = Reason;

    fn check(&self, facts: &ConnectionFacts, signed: Option<&Signed>) -> Result<Verified, Reason> {
        self.verify(facts, signed)
            .map_err(|refused| refused.audit_reason())
    }
}
