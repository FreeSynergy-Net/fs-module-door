//! The sessions the door holds.
//!
//! Pattern: Chain of fail-closed checks (login, check) over read-only ports, behind one Null answer ([`LoginNeeded`]); Registry keyed
//! by the connection. A session lives IN MEMORY ONLY and has no handle: the key is the connection it was opened on, so no copy of a
//! session can be carried to another connection, a script or a file.
//!
//! ```compile_fail
//! // a session is not Clone: nobody can keep a copy of it
//! fn is_clone<T: Clone>() {}
//! is_clone::<fs_door_session::Session>();
//! ```

use std::collections::{BTreeSet, HashMap};
use std::time::Duration;

use fs_connection_local_contract::ConnectionId;
use fs_connection_local_contract::names::ParticipantName;
use fs_core_os::PeerFacts;
use fs_core_time::{BootId, Ticks, TicksSource};
use fs_core_value::{PersonRef, Reference};

use crate::consent::{self, Consents, WallClock};
use crate::epochs::Epochs;
use crate::refusal::LoginNeeded;
use crate::seats::AiSeats;
use fs_door_guard::StopGuard;

use crate::switches::Switches;

/// The longest an AI session may live, whatever a setting says (the ceiling lives in code and can only be lowered).
pub const AI_CEILING: Duration = Duration::from_hours(1);

/// The most sessions the door holds at once. A session that ended is swept at the next login; a login past this number is refused
/// (the same [`LoginNeeded`]), so a program that opens many connections cannot grow the book without bound.
pub const MAX_SESSIONS: usize = 256;

/// The most sessions ONE seat (a name of one user) may hold at once (on different connections): a seat that opens many connections cannot fill the book
/// for the others. A login past this number is refused with the same [`LoginNeeded`].
pub const MAX_SESSIONS_PER_SEAT: usize = 16;

/// The lifetime asked by the human-only setting (the default is one hour); the effective lifetime never passes [`AI_CEILING`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lifetime(Duration);

impl Lifetime {
    /// The lifetime of the setting.
    #[must_use]
    pub const fn new(requested: Duration) -> Self {
        Self(requested)
    }

    /// The default: one hour.
    #[must_use]
    pub const fn default_hour() -> Self {
        Self(AI_CEILING)
    }

    /// What a session gets: the setting, never more than the ceiling.
    #[must_use]
    pub fn effective(self) -> Duration {
        self.0.min(AI_CEILING)
    }
}

/// What a connection asks at login. Nothing here is believed: `name` is a claim, the proof is the seat record, the user, the image
/// path the door measured and the peer facts the host measured on the socket.
#[derive(Clone, Debug)]
pub struct Login {
    /// The connection the session belongs to.
    pub connection: ConnectionId,
    /// What the host measured on the socket.
    pub peer: PeerFacts,
    /// The canonical path of the peer's program, as the door measured it.
    pub image_path: String,
    /// The name of the AI seat the caller asks to act as (`--as <name>`). There is no way to ask for a person.
    pub name: ParticipantName,
}

/// The ports a login and a check read, all read-only and read at the moment of the call.
pub struct Parts<'a> {
    /// The registered AI seats.
    pub seats: &'a dyn AiSeats,
    /// The consents of the owners: a registered seat without a live consent is not enrolled.
    pub consents: &'a dyn Consents,
    /// The wall clock the end of a consent is read on.
    pub wall: &'a dyn WallClock,
    /// The epochs of the seats.
    pub epochs: &'a Epochs<'a>,
    /// The live switch of the access of AIs.
    pub switches: &'a dyn Switches,
    /// The ONE stop state of the door: while the seats are held back (the stop is pulled, or its state is unreadable or old) no AI
    /// session opens and none answers.
    pub stop: &'a StopGuard,
    /// The boot clock (the boot id and the ticks of ONE look).
    pub clock: &'a dyn TicksSource,
    /// The lifetime of the setting.
    pub lifetime: Lifetime,
}

/// A session: the identity, who vouches for it, its words, where it came from and until when it lives. Not `Clone`.
#[derive(Debug)]
pub struct Session {
    name: ParticipantName,
    actor: Reference,
    voucher: PersonRef,
    words: BTreeSet<String>,
    peer: PeerFacts,
    image_path: String,
    boot: BootId,
    ends: Ticks,
    epoch: u64,
}

impl Session {
    /// The AI seat.
    #[must_use]
    pub fn name(&self) -> &ParticipantName {
        &self.name
    }

    /// The actor of the seat: the reference its stamps carry as caller.
    #[must_use]
    pub fn actor(&self) -> &Reference {
        &self.actor
    }

    /// The words the profile of the seat grants, in order.
    pub fn words(&self) -> impl Iterator<Item = &str> {
        self.words.iter().map(String::as_str)
    }

    /// The person who answers for the seat (attribution: "AI <name>, started by <person>").
    #[must_use]
    pub fn voucher(&self) -> &PersonRef {
        &self.voucher
    }

    /// Whether the profile of the seat grants this word.
    #[must_use]
    pub fn allows(&self, word: &str) -> bool {
        self.words.contains(word)
    }

    /// The end of the session on the boot clock.
    #[must_use]
    pub fn ends(&self) -> Ticks {
        self.ends
    }

    /// The epoch of the seat at login.
    #[must_use]
    pub fn epoch(&self) -> u64 {
        self.epoch
    }
}

/// The sessions of the door. It only answers who is logged in: the host still applies the access switch of AIs and the rule that an AI
/// never destroys on top of the words of a seat; a seat word is a ceiling, never a grant.
#[derive(Debug, Default)]
pub struct SessionBook {
    sessions: HashMap<ConnectionId, Session>,
}

/// The switches are read live; a switch that cannot be read is "closed".
fn switches_open(switches: &dyn Switches, stop: &StopGuard) -> Result<(), LoginNeeded> {
    match switches.mcp_enabled() {
        Ok(true) if !stop.seats_held() => Ok(()),
        _ => Err(LoginNeeded),
    }
}

impl SessionBook {
    /// An empty book.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Opens the session of an AI seat on its connection. A login on a connection that already has a session replaces it.
    ///
    /// # Errors
    /// [`LoginNeeded`], the same value for every cause: a switch off or unreadable, no such seat for this user, a program that is not
    /// the seat's, an unreadable store, no boot clock.
    pub fn login(&mut self, ask: &Login, parts: &Parts<'_>) -> Result<(), LoginNeeded> {
        self.sessions.remove(&ask.connection);
        switches_open(parts.switches, parts.stop)?;
        let seat = parts
            .seats
            .seat(&ask.peer.user, &ask.name)
            .map_err(|_| LoginNeeded)?
            .ok_or(LoginNeeded)?;
        if !seat.is_user(&ask.peer.user)
            || seat.image_path != ask.image_path
            || seat.name != ask.name
        {
            return Err(LoginNeeded);
        }
        if !consent::holds(parts.consents, parts.wall, &seat) {
            return Err(LoginNeeded);
        }
        let epoch = parts.epochs.current(&ask.name).map_err(|_| LoginNeeded)?;
        let (boot, now) = parts.clock.read().ok_or(LoginNeeded)?;
        let ends = now
            .checked_add(parts.lifetime.effective())
            .ok_or(LoginNeeded)?;
        self.sessions
            .retain(|_, held| held.boot == boot && now < held.ends);
        if self.sessions.len() >= MAX_SESSIONS {
            return Err(LoginNeeded);
        }
        let held = self
            .sessions
            .values()
            .filter(|s| s.name == seat.name && s.peer.user == ask.peer.user)
            .count();
        if held >= MAX_SESSIONS_PER_SEAT {
            return Err(LoginNeeded);
        }
        self.sessions.insert(
            ask.connection,
            Session {
                name: seat.name,
                actor: seat.actor,
                voucher: seat.voucher,
                words: seat.words.into_iter().collect(),
                peer: ask.peer.clone(),
                image_path: seat.image_path,
                boot,
                ends,
                epoch,
            },
        );
        Ok(())
    }

    /// The session of this connection, judged NOW: bound to the connection and to the same peer facts, on the same boot, not past its
    /// end, at the seat's current epoch, with the switches open. Every call asks this before anything else.
    ///
    /// # Errors
    /// [`LoginNeeded`], the same value for every cause.
    pub fn check(
        &self,
        connection: &ConnectionId,
        peer: &PeerFacts,
        parts: &Parts<'_>,
    ) -> Result<&Session, LoginNeeded> {
        let session = self.sessions.get(connection).ok_or(LoginNeeded)?;
        if &session.peer != peer {
            return Err(LoginNeeded);
        }
        switches_open(parts.switches, parts.stop)?;
        let (boot, now) = parts.clock.read().ok_or(LoginNeeded)?;
        if boot != session.boot || now >= session.ends {
            return Err(LoginNeeded);
        }
        let seat = parts
            .seats
            .seat(&session.peer.user, &session.name)
            .map_err(|_| LoginNeeded)?
            .ok_or(LoginNeeded)?;
        if seat.voucher != session.voucher
            || seat.actor != session.actor
            || seat.image_path != session.image_path
            || seat.words.iter().collect::<BTreeSet<_>>()
                != session.words.iter().collect::<BTreeSet<_>>()
            || !consent::holds(parts.consents, parts.wall, &seat)
        {
            return Err(LoginNeeded);
        }
        let epoch = parts
            .epochs
            .current(&session.name)
            .map_err(|_| LoginNeeded)?;
        if epoch != session.epoch {
            return Err(LoginNeeded);
        }
        Ok(session)
    }

    /// The connection ended: its session ends with it.
    pub fn end(&mut self, connection: &ConnectionId) {
        self.sessions.remove(connection);
    }

    /// How many sessions the door holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.sessions.len()
    }

    /// Whether the door holds no session.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty()
    }
}
