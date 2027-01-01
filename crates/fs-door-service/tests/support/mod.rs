//! Shared fakes: a counter, a private folder, a request, a decider.

#![allow(dead_code)]

use fs_core_os::ProcessStart;
use fs_core_os::UserId;
use std::os::unix::fs::PermissionsExt;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use fs_connection_local::Signed;
use fs_connection_local_contract::Acting;
use fs_connection_local_contract::ConnectionId;
use fs_connection_local_contract::names::{HostName, ParticipantName};
use fs_core_os::PeerFacts;
use fs_core_time::{BootId, Ticks, TicksSource};
use fs_core_value::CheckedName;
use fs_core_value::Reference;
use fs_door_service::{Decider, Declined, DoorKey, MintError, MintRequest, Minter};

pub struct Counter(pub Mutex<Option<Ticks>>);

impl Counter {
    pub fn at(secs: u64) -> Arc<Self> {
        Arc::new(Self(Mutex::new(Some(ms(secs * 1000)))))
    }
    pub fn set(&self, secs: u64) {
        *self.0.lock().unwrap() = Some(ms(secs * 1000));
    }
}

impl TicksSource for Counter {
    fn read(&self) -> Option<(BootId, Ticks)> {
        Some((BootId::parse("boot-1").ok()?, (*self.0.lock().unwrap())?))
    }
}

pub fn ms(millis: u64) -> Ticks {
    Ticks::since_boot(Duration::from_millis(millis))
}

pub fn private_dir() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    dir
}

pub fn peer() -> PeerFacts {
    PeerFacts {
        user: UserId::from_unix_uid(1000),
        pid: 42,
        started: ProcessStart::from_raw(5),
    }
}

pub fn ask() -> MintRequest {
    MintRequest {
        caller: Reference::parse("person:a").unwrap(),
        acting: Acting::Person,
        seat: None,
        delegated: None,
        audience: HostName::parse("host-x").unwrap(),
        audiences: Vec::new(),
        home: None,
        principal: None,
        peer: peer(),
        connection: ConnectionId::from_bytes([9; 16]),
        word: None,
        program: None,
    }
}

pub struct Yes;

impl Decider for Yes {
    fn decide(&self, _ask: &MintRequest, _origin: Acting, _epoch: u64) -> Result<(), Declined> {
        Ok(())
    }
}

pub struct No(pub &'static str);

impl Decider for No {
    fn decide(&self, _ask: &MintRequest, _origin: Acting, _epoch: u64) -> Result<(), Declined> {
        Err(Declined(self.0))
    }
}

pub fn minter(counter: &Arc<Counter>, dir: &tempfile::TempDir) -> Minter {
    Minter::new(
        DoorKey::create(dir.path()).unwrap(),
        counter.clone(),
        Duration::from_secs(300),
        3,
    )
    .unwrap()
}

// The helpers of the rows of the stamp of a run.
pub fn reference(text: &str) -> Reference {
    Reference::parse(text).unwrap()
}

pub fn parent_of(minter: &Minter, person: &str) -> Signed {
    let request = MintRequest {
        caller: reference(person),
        ..ask()
    };
    minter.mint(&request, &Yes).unwrap()
}

pub const RUN: &str = "urn:uuid:0192f5a0-7b1c-7cde-8f00-0000000000a1";

pub fn run_ask(run: &str) -> MintRequest {
    MintRequest {
        caller: reference(run),
        acting: Acting::Machine,
        seat: Some(seat("host-x")),
        principal: None,
        ..ask()
    }
}

pub fn seat(name: &str) -> ParticipantName {
    ParticipantName::parse(name).unwrap()
}

pub fn declined(code: &'static str) -> MintError {
    MintError::Declined(Declined(code))
}
