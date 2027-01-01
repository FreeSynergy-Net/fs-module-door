//! Rows of the stamp of a RUN: its principal is the one of the PARENT stamp the door verifies with its own key, never a field the
//! host sends; a forged, ended or older-epoch parent gives no stamp; a run keeps one principal while its parent lives.

#![cfg(unix)]

mod support;

use fs_connection_local::ConnectionFacts;
use fs_connection_local_contract::Acting;
use fs_core_value::{CheckedName as _, PartyKind, PersonRef};
use fs_door_client::DoorClient;
use fs_door_service::{DoorKey, MintRequest, Minter};
use support::{
    Counter, RUN, Yes, declined, minter, parent_of, peer, private_dir, reference, run_ask, seat,
};

#[test]
fn a_run_stamp_has_the_principal_of_its_parent_and_acts_as_a_run() {
    let (counter, dir) = (Counter::at(200), private_dir());
    let minter = minter(&counter, &dir);
    let parent = parent_of(&minter, "person:a");
    let signed = minter.mint_run(&run_ask(RUN), &parent, &Yes).unwrap();
    let door = DoorClient::new(
        DoorKey::load(dir.path()).unwrap().public(),
        "host-x",
        counter,
    );
    let facts = ConnectionFacts {
        connection: run_ask(RUN).connection,
        peer: peer(),
    };
    let verified = door.verify(&facts, Some(&signed)).unwrap();
    assert_eq!(verified.stamp().acting(), Acting::Run);
    assert_eq!(*verified.stamp().caller(), reference(RUN));
    assert_eq!(*verified.principal(), reference("person:a"));
    assert_eq!(verified.stamp().seat(), Some(&seat("host-x")));
}

#[test]
fn the_principal_of_the_request_is_not_believed_only_the_parent_counts() {
    let (counter, dir) = (Counter::at(200), private_dir());
    let minter = minter(&counter, &dir);
    let parent = parent_of(&minter, "person:a");
    let mut request = run_ask(RUN);
    request.delegated = Some(reference("person:mallory"));
    request.principal = Some(PersonRef {
        id: reference("person:mallory"),
        kind: PartyKind::Person,
        frozen_copy: None,
    });
    let signed = minter.mint_run(&request, &parent, &Yes).unwrap();
    let door = DoorClient::new(
        DoorKey::load(dir.path()).unwrap().public(),
        "host-x",
        counter,
    );
    let facts = ConnectionFacts {
        connection: request.connection,
        peer: peer(),
    };
    assert_eq!(
        *door.verify(&facts, Some(&signed)).unwrap().principal(),
        reference("person:a")
    );
}

#[test]
fn a_parent_that_another_key_signed_gives_no_stamp() {
    let counter = Counter::at(200);
    let (own, other) = (private_dir(), private_dir());
    let foreign = parent_of(&minter(&counter, &other), "person:a");
    assert_eq!(
        minter(&counter, &own)
            .mint_run(&run_ask(RUN), &foreign, &Yes)
            .unwrap_err(),
        declined("parent-invalid")
    );
}

#[test]
fn a_parent_with_a_changed_byte_gives_no_stamp() {
    let (counter, dir) = (Counter::at(200), private_dir());
    let minter = minter(&counter, &dir);
    let mut parent = parent_of(&minter, "person:a");
    parent.bytes[0] ^= 1;
    assert_eq!(
        minter.mint_run(&run_ask(RUN), &parent, &Yes).unwrap_err(),
        declined("parent-invalid")
    );
}

#[test]
fn an_ended_parent_gives_no_stamp() {
    let (counter, dir) = (Counter::at(200), private_dir());
    let minter = minter(&counter, &dir);
    let parent = parent_of(&minter, "person:a");
    counter.set(200 + 301);
    assert_eq!(
        minter.mint_run(&run_ask(RUN), &parent, &Yes).unwrap_err(),
        declined("parent-expired")
    );
}

#[test]
fn a_parent_of_an_older_rights_epoch_gives_no_stamp() {
    let (counter, dir) = (Counter::at(200), private_dir());
    let minter = minter(&counter, &dir);
    let parent = parent_of(&minter, "person:a");
    minter.raise_epoch().unwrap();
    assert_eq!(
        minter.mint_run(&run_ask(RUN), &parent, &Yes).unwrap_err(),
        declined("parent-stale")
    );
}

#[test]
fn a_second_ask_for_the_same_run_with_another_principal_is_refused_the_same_principal_passes() {
    let (counter, dir) = (Counter::at(200), private_dir());
    let minter = minter(&counter, &dir);
    let (by_a, by_b) = (
        parent_of(&minter, "person:a"),
        parent_of(&minter, "person:b"),
    );
    minter.mint_run(&run_ask(RUN), &by_a, &Yes).unwrap();
    assert_eq!(
        minter.mint_run(&run_ask(RUN), &by_b, &Yes).unwrap_err(),
        declined("principal-conflict")
    );
    minter.mint_run(&run_ask(RUN), &by_a, &Yes).unwrap();
}

#[test]
fn the_record_of_a_run_ends_with_its_parent() {
    let (counter, dir) = (Counter::at(200), private_dir());
    let minter = minter(&counter, &dir);
    let by_a = parent_of(&minter, "person:a");
    minter.mint_run(&run_ask(RUN), &by_a, &Yes).unwrap();
    counter.set(200 + 301);
    let by_b = parent_of(&minter, "person:b");
    minter.mint_run(&run_ask(RUN), &by_b, &Yes).unwrap();
}

#[test]
fn a_parent_not_yet_issued_on_this_counter_gives_no_stamp() {
    let (counter, dir) = (Counter::at(200), private_dir());
    let minter = minter(&counter, &dir);
    let parent = parent_of(&minter, "person:a");
    counter.set(100);
    assert_eq!(
        minter.mint_run(&run_ask(RUN), &parent, &Yes).unwrap_err(),
        declined("parent-invalid")
    );
}

/// The same counter and key, but another boot: a parent of the earlier boot is no use after a restart.
struct OtherBoot(std::sync::Arc<Counter>);

impl fs_core_time::TicksSource for OtherBoot {
    fn read(&self) -> Option<(fs_core_time::BootId, fs_core_time::Ticks)> {
        let (_, ticks) = self.0.read()?;
        Some((fs_core_time::BootId::parse("boot-2").ok()?, ticks))
    }
}

#[test]
fn a_parent_of_an_earlier_boot_gives_no_stamp() {
    let (counter, dir) = (Counter::at(200), private_dir());
    let parent = parent_of(&minter(&counter, &dir), "person:a");
    let later = Minter::new(
        DoorKey::load(dir.path()).unwrap(),
        std::sync::Arc::new(OtherBoot(counter)),
        std::time::Duration::from_secs(300),
        3,
    )
    .unwrap();
    assert_eq!(
        later.mint_run(&run_ask(RUN), &parent, &Yes).unwrap_err(),
        declined("parent-invalid")
    );
}

#[test]
fn a_seated_peer_that_is_not_the_host_of_the_parent_gets_no_run_stamp() {
    let (counter, dir) = (Counter::at(200), private_dir());
    let minter = minter(&counter, &dir);
    let parent = parent_of(&minter, "person:a");
    let mut other = run_ask(RUN);
    other.seat = Some(seat("host-y"));
    assert_eq!(
        minter.mint_run(&other, &parent, &Yes).unwrap_err(),
        declined("parent-not-asker")
    );
    let mut unseated = run_ask(RUN);
    unseated.seat = None;
    assert_eq!(
        minter.mint_run(&unseated, &parent, &Yes).unwrap_err(),
        declined("parent-not-asker")
    );
}

#[test]
fn the_record_of_runs_has_a_bound_and_a_known_run_still_passes() {
    let (counter, dir) = (Counter::at(200), private_dir());
    let minter = minter(&counter, &dir).with_run_limit(1);
    let parent = parent_of(&minter, "person:a");
    minter.mint_run(&run_ask(RUN), &parent, &Yes).unwrap();
    minter.mint_run(&run_ask(RUN), &parent, &Yes).unwrap();
    let other_run = "urn:uuid:0192f5a0-7b1c-7cde-8f00-0000000000a2";
    assert_eq!(
        minter
            .mint_run(&run_ask(other_run), &parent, &Yes)
            .unwrap_err(),
        declined("runs-full")
    );
}

#[test]
fn an_asker_that_is_not_a_host_gets_no_run_stamp_and_a_limit_of_zero_is_one() {
    let (counter, dir) = (Counter::at(200), private_dir());
    let minter = minter(&counter, &dir).with_run_limit(0);
    let parent = parent_of(&minter, "person:a");
    let mut ai_named_like_a_host = run_ask(RUN);
    ai_named_like_a_host.acting = Acting::Ai;
    assert_eq!(
        minter
            .mint_run(&ai_named_like_a_host, &parent, &Yes)
            .unwrap_err(),
        declined("asker-not-host")
    );
    minter.mint_run(&run_ask(RUN), &parent, &Yes).unwrap();
}

#[test]
fn a_run_reference_that_is_no_uuid_reference_gets_no_stamp() {
    let (counter, dir) = (Counter::at(200), private_dir());
    let minter = minter(&counter, &dir);
    let parent = parent_of(&minter, "person:a");
    assert_eq!(
        minter
            .mint_run(&run_ask("person:b"), &parent, &Yes)
            .unwrap_err(),
        declined("run-shape")
    );
}

#[test]
fn a_run_held_by_one_seat_cannot_be_taken_by_another_seat() {
    let (counter, dir) = (Counter::at(200), private_dir());
    let minter = minter(&counter, &dir);
    let parent = parent_of(&minter, "person:a");
    minter.mint_run(&run_ask(RUN), &parent, &Yes).unwrap();
    // another host asks for the same run id: it must be the audience of the parent, so it gets a parent of its own audience
    let host_y = fs_connection_local_contract::names::HostName::parse("host-y").unwrap();
    let other = minter
        .mint(
            &MintRequest {
                caller: reference("person:a"),
                audience: host_y.clone(),
                audiences: Vec::new(),
                ..support::ask()
            },
            &Yes,
        )
        .unwrap();
    let mut other_seat = run_ask(RUN);
    other_seat.seat = Some(seat("host-y"));
    other_seat.audience = host_y;
    assert_eq!(
        minter.mint_run(&other_seat, &other, &Yes).unwrap_err(),
        declined("run-taken")
    );
}
