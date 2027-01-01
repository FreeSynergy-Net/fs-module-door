//! Pattern: Test rows (the session step: login, the check on every call, the epochs, the switches, the public words).

use fs_core_os::ProcessStart;
use fs_core_os::UserId;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use fs_connection_local_contract::ConnectionId;
use fs_connection_local_contract::names::ParticipantName;
use fs_core_os::PeerFacts;
use fs_core_time::{BootId, Ticks, TicksSource, Utc};
use fs_core_value::{CheckedName, CommandWord, ModuleName, PartyKind, PersonRef, Reference};
use fs_door_guard::{
    Capability, StopGuard, StopReading, StopScope, StopSource, StopState, StopUnreadable,
};

use crate::{
    AI_CEILING, AiSeat, AiSeats, Consent, EpochStore, Epochs, LOGIN_NEEDED, Lifetime, Login,
    LoginNeeded, MAX_SESSIONS, MAX_SESSIONS_PER_SEAT, Parts, PublicWords, SeatsFailure,
    SessionBook, StoreFailure, Switches, SwitchesFailure,
};

fn person(n: u8) -> PersonRef {
    PersonRef {
        id: Reference::parse(&format!(
            "urn:uuid:00000000-0000-4000-8000-0000000000{n:02}"
        ))
        .unwrap(),
        kind: PartyKind::Person,
        frozen_copy: None,
    }
}

fn name(text: &str) -> ParticipantName {
    ParticipantName::from_spelling(text).unwrap()
}

struct Seats {
    list: Vec<AiSeat>,
    broken: Cell<bool>,
}

impl AiSeats for Seats {
    fn seat(&self, user: &UserId, name: &ParticipantName) -> Result<Option<AiSeat>, SeatsFailure> {
        if self.broken.get() {
            return Err(SeatsFailure);
        }
        Ok(self
            .list
            .iter()
            .find(|s| s.is_user(user) && &s.name == name)
            .cloned())
    }

    fn vouched_by(&self, voucher: &PersonRef) -> Result<Vec<ParticipantName>, SeatsFailure> {
        Ok(self
            .list
            .iter()
            .filter(|s| &s.voucher == voucher)
            .map(|s| s.name.clone())
            .collect())
    }
}

#[derive(Default)]
struct Store {
    map: RefCell<HashMap<String, u64>>,
    broken: Cell<bool>,
}

impl EpochStore for Store {
    fn read(&self, seat: &ParticipantName) -> Result<u64, StoreFailure> {
        if self.broken.get() {
            return Err(StoreFailure);
        }
        Ok(self
            .map
            .borrow()
            .get(&format!("{seat:?}"))
            .copied()
            .unwrap_or(0))
    }

    fn write(&self, seat: &ParticipantName, epoch: u64) -> Result<(), StoreFailure> {
        if self.broken.get() {
            return Err(StoreFailure);
        }
        self.map.borrow_mut().insert(format!("{seat:?}"), epoch);
        Ok(())
    }
}

struct Switch {
    mcp: Cell<Result<bool, SwitchesFailure>>,
}

/// The stop state of the door as a row sets it: open, pulled for the seats, or unreadable.
#[derive(Clone, Copy)]
enum Stop {
    Open,
    Pulled,
    Unreadable,
}

struct StopCell(Arc<Mutex<Stop>>);

impl StopSource for StopCell {
    fn reading(&self) -> Result<StopReading, StopUnreadable> {
        match *self.0.lock().unwrap() {
            Stop::Open => Ok(StopReading {
                state: StopState::Open,
                age: Duration::ZERO,
                id: 0,
            }),
            Stop::Pulled => Ok(StopReading {
                state: StopState::Stopped(StopScope::Seats),
                age: Duration::ZERO,
                id: 1,
            }),
            Stop::Unreadable => Err(StopUnreadable),
        }
    }
}

impl Switches for Switch {
    fn mcp_enabled(&self) -> Result<bool, SwitchesFailure> {
        self.mcp.get()
    }
}

struct Clock {
    boot: Mutex<BootId>,
    millis: AtomicU64,
    away: AtomicBool,
}

impl Clock {
    fn set_ticks(&self, at: Duration) {
        self.millis
            .store(u64::try_from(at.as_millis()).unwrap(), Ordering::SeqCst);
    }

    fn set_boot(&self, id: BootId) {
        *self.boot.lock().unwrap() = id;
    }

    fn set_away(&self, away: bool) {
        self.away.store(away, Ordering::SeqCst);
    }
}

impl TicksSource for Clock {
    fn read(&self) -> Option<(BootId, Ticks)> {
        (!self.away.load(Ordering::SeqCst)).then(|| {
            (
                self.boot.lock().unwrap().clone(),
                Ticks::since_boot(Duration::from_millis(self.millis.load(Ordering::SeqCst))),
            )
        })
    }
}

struct World {
    consents: Consenting,
    wall: Wall,
    seats: Seats,
    store: Store,
    switches: Switch,
    stop_state: Arc<Mutex<Stop>>,
    stop: StopGuard,
    clock: Clock,
    lifetime: Lifetime,
}

fn reopen_word() -> Capability {
    Capability::new(
        ModuleName::parse("fs-module-guard").unwrap(),
        CommandWord::parse("reopen").unwrap(),
    )
}

fn world() -> World {
    let stop_state = Arc::new(Mutex::new(Stop::Open));
    let consent_of = |seat: &str, owner: u8| Consent {
        seat: name(seat),
        owner: person(owner),
        until: Utc::from_millis(CONSENT_END),
    };
    World {
        consents: Consenting {
            list: RefCell::new(vec![
                consent_of("claude-strategy", 1),
                consent_of("claude-reader", 1),
                consent_of("other-seat", 2),
            ]),
            broken: Cell::new(false),
        },
        wall: Wall(Cell::new(Some(WALL_NOW))),
        seats: Seats {
            list: vec![
                AiSeat {
                    name: name("claude-strategy"),
                    uid: 1000,
                    image_path: "/usr/bin/fs-starter".to_owned(),
                    actor: person(0xa1).id,
                    voucher: person(1),
                    words: vec!["workflow/list".to_owned(), "workflow/run".to_owned()],
                },
                AiSeat {
                    name: name("claude-reader"),
                    uid: 1000,
                    image_path: "/usr/bin/fs-starter".to_owned(),
                    actor: person(0xa2).id,
                    voucher: person(1),
                    words: vec!["workflow/list".to_owned()],
                },
                AiSeat {
                    name: name("other-seat"),
                    uid: 1000,
                    image_path: "/usr/bin/fs-starter".to_owned(),
                    actor: person(0xa3).id,
                    voucher: person(2),
                    words: vec![],
                },
            ],
            broken: Cell::new(false),
        },
        store: Store::default(),
        switches: Switch {
            mcp: Cell::new(Ok(true)),
        },
        stop: StopGuard::new(
            Box::new(StopCell(Arc::clone(&stop_state))),
            reopen_word(),
            Duration::from_secs(3),
        ),
        stop_state,
        clock: Clock {
            boot: Mutex::new(BootId::parse("boot-1").unwrap()),
            millis: AtomicU64::new(100_000),
            away: AtomicBool::new(false),
        },
        lifetime: Lifetime::default_hour(),
    }
}

impl World {
    fn parts<'a>(&'a self, epochs: &'a Epochs<'a>) -> Parts<'a> {
        Parts {
            seats: &self.seats,
            consents: &self.consents,
            wall: &self.wall,
            epochs,
            switches: &self.switches,
            stop: &self.stop,
            clock: &self.clock,
            lifetime: self.lifetime,
        }
    }
}

fn peer(pid: u32) -> PeerFacts {
    PeerFacts {
        user: UserId::from_unix_uid(1000),
        pid,
        started: ProcessStart::from_raw(50),
    }
}

fn connection(n: u8) -> ConnectionId {
    ConnectionId::from_bytes([n; 16])
}

fn ask(n: u8, as_name: &str) -> Login {
    Login {
        connection: connection(n),
        peer: peer(4242),
        image_path: "/usr/bin/fs-starter".to_owned(),
        name: name(as_name),
    }
}

mod consent_rows;
mod consent_write_rows;
mod consenting;
use consenting::{CONSENT_END, Consenting, WALL_NOW, Wall};
mod epoch_rows;
mod login_rows;
