//! `Minter`: the one place a stamp is signed, and only after the decider said yes.
//!
//! Pattern: Template Method (decide, then build, then sign: in that order, in one function) over a Strategy (the [`Decider`] is
//! the guard chain, the read model and the confirmations, behind one port). A stamp is bound to the connection, the audience and the
//! peer it is made for, to the boot of the counter, and to the rights epoch of the moment; its life is data, never over the ceiling.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ed25519_dalek::Signer as _;
use fs_connection_local::Signed;
use fs_connection_local_contract::Acting;
use fs_connection_local_contract::ConnectionId;
use fs_connection_local_contract::Stamp;
use fs_connection_local_contract::StampParts;
use fs_connection_local_contract::StampProgram;
use fs_connection_local_contract::StampedWord;
use fs_connection_local_contract::canonical::{DOMAIN_TAG, encode};
use fs_connection_local_contract::names::HostName;
use fs_connection_local_contract::names::ParticipantName;
use fs_core_os::PeerFacts;
use fs_core_time::{Ticks, TicksSource};
use fs_core_value::{PartyKind, PersonRef, Reference};
use fs_door_client::{EPOCH_DOMAIN_TAG, LIFE_CEILING, SignedEpoch, epoch_bytes};

use crate::DoorKey;

mod run;

/// What a connection asks the door for. Nothing here is believed: the [`Decider`] judges it before anything is signed.
#[derive(Clone, Debug)]
pub struct MintRequest {
    /// The actor.
    pub caller: Reference,
    /// In which way it acts.
    pub acting: Acting,
    /// Its seat, when it holds one.
    pub seat: Option<ParticipantName>,
    /// The person it acts for (a delegated stamp), when it does.
    pub delegated: Option<Reference>,
    /// The one host the stamp is for.
    pub audience: HostName,
    /// The hosts the seat record of this actor allows a stamp for: read from the SAME record, and so the SAME measurement of the peer, as
    /// the seat itself (the door measures the peer once per ask); the decider never measures the peer again.
    pub audiences: Vec<HostName>,
    /// The home of the actor.
    pub home: Option<Reference>,
    /// The person the actor answers to, from the door's own record (never from the body of the ask).
    pub principal: Option<PersonRef>,
    /// The peer facts the HOST measured on the socket.
    pub peer: PeerFacts,
    /// The id the host made for the connection.
    pub connection: ConnectionId,
    /// The one command (module and word) the stamp is made for (a session seat asks for one command at a time); `None` for a stamp that
    /// is not bound to a command. The host refuses any other command.
    pub word: Option<StampedWord>,
    /// The program that asked, from the door's OWN measurement of the peer image against the installed catalog, never from a caller;
    /// `None` while the door has no such measurement.
    pub program: Option<StampProgram>,
}

/// The principal of the stamp, always from the door's own records and never from the body of the ask: a person acting alone is its
/// own principal; an AI, a machine or a run has the person its seat or session record names, and without a record, or with one that is not a
/// person, it gets no stamp (never a guess); an ask that names another person to act for than the record is refused.
fn principal_of(ask: &MintRequest) -> Result<Reference, Declined> {
    if ask.acting == Acting::Person {
        return match &ask.delegated {
            Some(other) if *other != ask.caller => Err(Declined("principal-conflict")),
            _ => Ok(ask.caller.clone()),
        };
    }
    let person = match &ask.principal {
        Some(record) if record.kind == PartyKind::Person => &record.id,
        Some(_) => return Err(Declined("principal-not-person")),
        None => return Err(Declined("principal-missing")),
    };
    // The record decides: an ask that names another person to act for is a conflict, never believed.
    match &ask.delegated {
        Some(other) if other != person => Err(Declined("principal-conflict")),
        _ => Ok(person.clone()),
    }
}

/// The decision said no. The code is for the door's own audit; the asker is told nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Declined(pub &'static str);

/// Whether this connection may have this stamp: the guard chain, the read model and the confirmations of the door.
pub trait Decider {
    /// Judges the request under the rights epoch read ONCE before the decision; the stamp carries exactly that epoch. `origin` is the kind
    /// of the actor that started the chain the stamp belongs to (the own acting of a stamp that is not a run; for a run the origin of the
    /// VERIFIED parent, never from the ask): every decision about an AI or a machine reads it, not `ask.acting`.
    ///
    /// # Errors
    /// [`Declined`] with the code for the audit.
    fn decide(&self, ask: &MintRequest, origin: Acting, epoch: u64) -> Result<(), Declined>;
}

/// Why nothing was signed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MintError {
    /// The decider said no.
    Declined(Declined),
    /// The configured life is zero, not whole milliseconds, or over the ceiling.
    BadLife,
    /// This family has no boot-time counter (fail closed).
    NoCounter,
    /// A value does not fit the canonical form, or no random bytes.
    Unsignable,
}

/// How many runs the door keeps a record of at the same time, unless the settings say another number. A run past the bound gets no stamp
/// (`runs-full`) until a parent ends; the bound is data, never a reason to forget a record early.
pub const DEFAULT_RUN_LIMIT: usize = 4096;

/// What the door keeps of a run it stamped: its principal and its origin (kind and seat of the first actor), bound for the life of the
/// parent stamp. A later ask for the same run with another principal or another origin is a conflict.
pub(crate) struct RunRecord {
    /// The seat of the host that asked for the run: another seat cannot take the run over.
    pub(crate) seat: ParticipantName,
    pub(crate) principal: Reference,
    pub(crate) origin: (Acting, Option<ParticipantName>),
    pub(crate) ends: Ticks,
}

/// The signing side of the door.
pub struct Minter {
    key: DoorKey,
    ticks: Arc<dyn TicksSource>,
    life: Duration,
    epoch: AtomicU64,
    /// The door's own record of the runs it stamped: the run, its principal and when the record ends (the end of the parent stamp).
    runs: Mutex<HashMap<Reference, RunRecord>>,
    /// How many runs the record holds at most (data; the default is [`DEFAULT_RUN_LIMIT`]).
    run_limit: usize,
}

impl Minter {
    /// A minter. `life` is the default life of a stamp (data, from the settings of the door); `epoch` is the rights epoch the door
    /// starts at (kept by the door across restarts, so it never goes back).
    ///
    /// # Errors
    /// [`MintError::BadLife`].
    pub fn new(
        key: DoorKey,
        ticks: Arc<dyn TicksSource>,
        life: Duration,
        epoch: u64,
    ) -> Result<Self, MintError> {
        let whole = life.subsec_nanos().is_multiple_of(1_000_000);
        if life.is_zero() || life > LIFE_CEILING || !whole {
            return Err(MintError::BadLife);
        }
        Ok(Self {
            key,
            ticks,
            life,
            epoch: AtomicU64::new(epoch),
            runs: Mutex::new(HashMap::new()),
            run_limit: DEFAULT_RUN_LIMIT,
        })
    }

    /// Another bound for the record of runs (data from the settings of the door).
    #[must_use]
    ///
    /// The floor is 1: a limit of 0 would refuse every run without saying so, so it is raised to 1.
    pub const fn with_run_limit(mut self, limit: usize) -> Self {
        self.run_limit = if limit == 0 { 1 } else { limit };
        self
    }

    /// The rights epoch now.
    #[must_use]
    pub fn epoch(&self) -> u64 {
        self.epoch.load(Ordering::SeqCst)
    }

    /// Mints the stamp of one connection: the decider first, then the stamp, then the signature.
    ///
    /// # Errors
    /// [`MintError`]; nothing is signed on an error.
    pub fn mint(&self, ask: &MintRequest, decider: &dyn Decider) -> Result<Signed, MintError> {
        // A stamp that is not a run is its OWN origin (kind and seat); a request of acting `Run` has no origin of its own and
        // is refused HERE, before the decider sees it (the origin is never a run): runs are made only by `mint_run`, which copies the
        // origin of the verified parent.
        if ask.acting == Acting::Run {
            return Err(MintError::Declined(Declined("run-needs-parent")));
        }
        self.mint_with_origin(ask, (ask.acting, ask.seat.clone()), decider)
    }

    /// Mints with the given origin (kind and seat of the actor that started the chain).
    fn mint_with_origin(
        &self,
        ask: &MintRequest,
        origin: (Acting, Option<ParticipantName>),
        decider: &dyn Decider,
    ) -> Result<Signed, MintError> {
        // The epoch is read ONCE, before the decision, and the stamp carries that very value: a right that changes while the
        // decider runs raises the epoch, so a stamp made on the old decision is already older than the epoch clients hear.
        let epoch = self.epoch();
        decider
            .decide(ask, origin.0, epoch)
            .map_err(MintError::Declined)?;
        let principal = principal_of(ask).map_err(MintError::Declined)?;
        let (boot, now) = self.counter()?;
        let mut nonce = vec![0_u8; 16];
        fs_os_unix_peer::random(&mut nonce).map_err(|_| MintError::Unsignable)?;
        let parts = StampParts {
            caller: ask.caller.clone(),
            acting: ask.acting,
            seat: ask.seat.clone(),
            delegated: ask.delegated.clone(),
            principal,
            origin_acting: origin.0,
            origin_seat: origin.1,
            audience: ask.audience.clone(),
            home: ask.home.clone(),
            peer: ask.peer.clone(),
            connection: ask.connection,
            word: ask.word.clone(),
            program: ask.program.clone(),
            boot,
            issued: now,
            expiry: now.checked_add(self.life).ok_or(MintError::Unsignable)?,
            rights_epoch: epoch,
            nonce,
            protected: Vec::new(),
        };
        let bytes = encode(&Stamp::from_parts(parts)).map_err(|_| MintError::Unsignable)?;
        Ok(Signed {
            signature: self.sign(DOMAIN_TAG, &bytes),
            bytes,
        })
    }

    /// A right, seat, group or door rule changed: raises the epoch by one and returns the signed event to announce.
    ///
    /// # Errors
    /// [`MintError`].
    pub fn raise_epoch(&self) -> Result<SignedEpoch, MintError> {
        self.epoch.fetch_add(1, Ordering::SeqCst);
        self.announce_epoch()
    }

    /// The signed event of the current epoch with a fresh issue time (clients need one within the ceiling to keep writes open).
    ///
    /// # Errors
    /// [`MintError`].
    pub fn announce_epoch(&self) -> Result<SignedEpoch, MintError> {
        let (boot, now) = self.counter()?;
        let bytes = epoch_bytes(&boot, self.epoch(), now).ok_or(MintError::Unsignable)?;
        Ok(SignedEpoch {
            signature: self.sign(EPOCH_DOMAIN_TAG, &bytes),
            bytes,
        })
    }

    fn counter(&self) -> Result<(fs_core_time::BootId, Ticks), MintError> {
        let Some((boot, now)) = self.ticks.read() else {
            return Err(MintError::NoCounter);
        };
        // Whole milliseconds: the canonical form has no finer unit.
        let millis = u64::try_from(now.elapsed().as_millis()).map_err(|_| MintError::Unsignable)?;
        Ok((boot, Ticks::since_boot(Duration::from_millis(millis))))
    }

    fn sign(&self, tag: &str, bytes: &[u8]) -> [u8; 64] {
        let mut message = Vec::with_capacity(tag.len() + bytes.len());
        message.extend_from_slice(tag.as_bytes());
        message.extend_from_slice(bytes);
        self.key.signing().sign(&message).to_bytes()
    }
}
