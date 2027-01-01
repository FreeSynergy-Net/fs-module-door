//! Rows of the minter: what it signs is what the door clients accept, and nothing is signed without a yes.

#![cfg(unix)]

mod support;

use std::sync::Arc;
use std::time::Duration;

use fs_connection_local::ConnectionFacts;
use fs_door_client::{DoorClient, LIFE_CEILING, Reason};
use fs_door_service::{Declined, DoorKey, MintError, Minter};
use support::{Counter, No, Yes, ask, minter, peer, private_dir};

fn client_of(minter_key: &DoorKey, counter: &Arc<Counter>) -> DoorClient {
    DoorClient::new(minter_key.public(), "host-x", counter.clone())
}

fn facts() -> ConnectionFacts {
    ConnectionFacts {
        connection: ask().connection,
        peer: peer(),
    }
}

#[test]
fn a_minted_stamp_is_accepted_by_the_door_client_of_that_connection_only() {
    let (counter, dir) = (Counter::at(200), private_dir());
    let minter = minter(&counter, &dir);
    let door = client_of(&DoorKey::load(dir.path()).unwrap(), &counter);
    let signed = minter.mint(&ask(), &Yes).unwrap();
    let verified = door.verify(&facts(), Some(&signed)).unwrap();
    assert_eq!(verified.stamp().rights_epoch(), 3);
    assert_eq!(
        verified
            .stamp()
            .expiry()
            .elapsed()
            .checked_sub(verified.stamp().issued().elapsed())
            .unwrap(),
        Duration::from_secs(300)
    );
    let other = ConnectionFacts {
        connection: fs_connection_local_contract::ConnectionId::from_bytes([1; 16]),
        ..facts()
    };
    assert_eq!(
        door.verify(&other, Some(&signed))
            .unwrap_err()
            .audit_reason(),
        Reason::Connection
    );
}

#[test]
fn a_no_of_the_decider_signs_nothing_and_names_its_code_only_to_the_caller_of_mint() {
    let (counter, dir) = (Counter::at(200), private_dir());
    let result = minter(&counter, &dir).mint(&ask(), &No("seat-unknown"));
    assert_eq!(
        result.unwrap_err(),
        MintError::Declined(Declined("seat-unknown"))
    );
}

#[test]
fn the_life_is_data_but_never_zero_fractional_or_over_the_ceiling() {
    let (counter, dir) = (Counter::at(200), private_dir());
    let key = || DoorKey::create(dir.path()).ok();
    let bad = |life| {
        Minter::new(
            DoorKey::load(dir.path()).unwrap_or_else(|_| key().unwrap()),
            counter.clone(),
            life,
            1,
        )
        .err()
    };
    assert_eq!(bad(Duration::ZERO), Some(MintError::BadLife));
    assert_eq!(
        bad(LIFE_CEILING + Duration::from_millis(1)),
        Some(MintError::BadLife)
    );
    assert_eq!(bad(Duration::from_micros(1500)), Some(MintError::BadLife));
    assert_eq!(bad(LIFE_CEILING), None);
}

#[test]
fn every_stamp_has_its_own_nonce() {
    let (counter, dir) = (Counter::at(200), private_dir());
    let minter = minter(&counter, &dir);
    let (a, b) = (
        minter.mint(&ask(), &Yes).unwrap(),
        minter.mint(&ask(), &Yes).unwrap(),
    );
    assert_ne!(a.bytes, b.bytes);
}

#[test]
fn without_a_boot_counter_nothing_is_signed() {
    let (counter, dir) = (Counter::at(200), private_dir());
    let minter = minter(&counter, &dir);
    *counter.0.lock().unwrap() = None;
    assert_eq!(minter.mint(&ask(), &Yes).unwrap_err(), MintError::NoCounter);
    assert_eq!(minter.announce_epoch().unwrap_err(), MintError::NoCounter);
}

#[test]
fn raising_the_epoch_retires_the_old_stamps_once_the_clients_heard_it() {
    let (counter, dir) = (Counter::at(200), private_dir());
    let minter = minter(&counter, &dir);
    let door = client_of(&DoorKey::load(dir.path()).unwrap(), &counter);
    let old = minter.mint(&ask(), &Yes).unwrap();
    assert!(door.verify(&facts(), Some(&old)).is_ok());
    door.hear_epoch(&minter.raise_epoch().unwrap()).unwrap();
    assert_eq!(minter.epoch(), 4);
    assert_eq!(
        door.verify(&facts(), Some(&old))
            .unwrap_err()
            .audit_reason(),
        Reason::Epoch
    );
    let fresh = minter.mint(&ask(), &Yes).unwrap();
    assert!(
        door.verify(&facts(), Some(&fresh))
            .unwrap()
            .writes_allowed()
    );
}

#[test]
fn a_refresh_event_carries_a_fresh_issue_time_and_keeps_writes_open() {
    let (counter, dir) = (Counter::at(200), private_dir());
    let minter = minter(&counter, &dir);
    let door = client_of(&DoorKey::load(dir.path()).unwrap(), &counter);
    door.hear_epoch(&minter.announce_epoch().unwrap()).unwrap();
    counter.set(200 + 800);
    door.hear_epoch(&minter.announce_epoch().unwrap()).unwrap();
    counter.set(200 + 800 + 800);
    let stamp = minter.mint(&ask(), &Yes).unwrap();
    assert!(
        door.verify(&facts(), Some(&stamp))
            .unwrap()
            .writes_allowed()
    );
}

/// A decider that lets a right change WHILE it decides: it raises the epoch from inside `decide`.
struct Raising<'a>(
    &'a Minter,
    std::sync::Mutex<Vec<fs_door_client::SignedEpoch>>,
);

impl fs_door_service::Decider for Raising<'_> {
    fn decide(
        &self,
        _ask: &fs_door_service::MintRequest,
        _origin: fs_connection_local_contract::Acting,
        _epoch: u64,
    ) -> Result<(), Declined> {
        self.1.lock().unwrap().push(self.0.raise_epoch().unwrap());
        Ok(())
    }
}

#[test]
fn a_right_that_changes_while_the_decider_runs_gives_a_stamp_older_than_the_new_epoch() {
    let (counter, dir) = (Counter::at(200), private_dir());
    let minter = minter(&counter, &dir);
    let door = client_of(&DoorKey::load(dir.path()).unwrap(), &counter);
    let decider = Raising(&minter, std::sync::Mutex::new(Vec::new()));
    let signed = minter.mint(&ask(), &decider).unwrap();
    // The stamp carries the epoch read BEFORE the decision (3), not the one raised during it (4).
    assert_eq!(minter.epoch(), 4);
    let event = decider.1.lock().unwrap().pop().unwrap();
    door.hear_epoch(&event).unwrap();
    assert_eq!(
        door.verify(&facts(), Some(&signed))
            .unwrap_err()
            .audit_reason(),
        Reason::Epoch
    );
}
