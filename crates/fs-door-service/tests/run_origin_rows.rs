//! Rows of the origin of a run: the door copies the kind and the seat of the first actor from the VERIFIED parent through every
//! chain level, never from the ask, and the record of a run binds it.

#![cfg(unix)]

mod support;

use fs_connection_local::{ConnectionFacts, Signed};
use fs_connection_local_contract::names::HostName;
use fs_connection_local_contract::{Acting, StampedWord};
use fs_core_value::{CheckedName as _, PartyKind, PersonRef};
use fs_door_client::{Ask, DoorClient, RunOf, Verified};
use fs_door_service::{DoorKey, MintRequest};
use support::{
    Counter, RUN, Yes, ask, declined, minter, parent_of, peer, private_dir, reference, run_ask,
    seat,
};

fn ai_request() -> MintRequest {
    MintRequest {
        caller: reference("urn:uuid:0192f5a0-7b1c-7cde-8f00-123456789abd"),
        acting: Acting::Ai,
        seat: Some(seat("claude-1")),
        principal: Some(PersonRef {
            id: reference("person:a"),
            kind: PartyKind::Person,
            frozen_copy: None,
        }),
        ..ask()
    }
}

/// What the host sees of a stamp: the door client of that host checks it.
fn seen(dir: &tempfile::TempDir, counter: std::sync::Arc<Counter>, signed: &Signed) -> Verified {
    let door = DoorClient::new(
        DoorKey::load(dir.path()).unwrap().public(),
        "host-x",
        counter,
    );
    let facts = ConnectionFacts {
        connection: ask().connection,
        peer: peer(),
    };
    door.verify(&facts, Some(signed)).unwrap()
}

#[test]
fn a_parent_that_is_an_ai_gives_a_run_stamp_that_keeps_the_ai_mark_and_its_seat() {
    let (counter, dir) = (Counter::at(200), private_dir());
    let minter = minter(&counter, &dir);
    let parent = minter.mint(&ai_request(), &Yes).unwrap();
    let run = minter.mint_run(&run_ask(RUN), &parent, &Yes).unwrap();
    let verified = seen(&dir, counter, &run);
    assert_eq!(verified.stamp().acting(), Acting::Run);
    assert_eq!(verified.origin_acting(), Acting::Ai);
    assert_eq!(verified.origin_seat(), Some(&seat("claude-1")));
    assert_eq!(*verified.principal(), reference("person:a"));
}

#[test]
fn a_chain_of_runs_keeps_the_origin_of_the_first_actor() {
    let (counter, dir) = (Counter::at(200), private_dir());
    let minter = minter(&counter, &dir);
    let parent = minter.mint(&ai_request(), &Yes).unwrap();
    let first = minter.mint_run(&run_ask(RUN), &parent, &Yes).unwrap();
    let second = minter
        .mint_run(
            &run_ask("urn:uuid:0192f5a0-7b1c-7cde-8f00-0000000000a2"),
            &first,
            &Yes,
        )
        .unwrap();
    let verified = seen(&dir, counter, &second);
    assert_eq!(verified.origin_acting(), Acting::Ai);
    assert_eq!(verified.origin_seat(), Some(&seat("claude-1")));
}

#[test]
fn a_machine_parent_gives_a_run_with_origin_machine() {
    let (counter, dir) = (Counter::at(200), private_dir());
    let minter = minter(&counter, &dir);
    let machine = MintRequest {
        acting: Acting::Machine,
        ..ai_request()
    };
    let parent = minter.mint(&machine, &Yes).unwrap();
    let run = minter.mint_run(&run_ask(RUN), &parent, &Yes).unwrap();
    assert_eq!(seen(&dir, counter, &run).origin_acting(), Acting::Machine);
}

#[test]
fn the_same_run_asked_again_with_a_parent_of_another_origin_is_refused_even_for_the_same_principal()
{
    let (counter, dir) = (Counter::at(200), private_dir());
    let minter = minter(&counter, &dir);
    let by_ai = minter.mint(&ai_request(), &Yes).unwrap();
    let by_person = parent_of(&minter, "person:a");
    minter.mint_run(&run_ask(RUN), &by_ai, &Yes).unwrap();
    assert_eq!(
        minter
            .mint_run(&run_ask(RUN), &by_person, &Yes)
            .unwrap_err(),
        declined("origin-conflict")
    );
    // the same origin and principal still passes
    minter.mint_run(&run_ask(RUN), &by_ai, &Yes).unwrap();
}

#[test]
fn a_person_parent_gives_a_run_with_origin_person_and_the_origin_is_never_taken_from_the_ask() {
    let (counter, dir) = (Counter::at(200), private_dir());
    let minter = minter(&counter, &dir);
    let parent = parent_of(&minter, "person:a");
    // the ask is an AI seat's request with an AI mark: the run still has the origin of the VERIFIED parent
    let mut request = run_ask(RUN);
    request.seat = Some(seat("host-x"));
    let run = minter.mint_run(&request, &parent, &Yes).unwrap();
    let verified = seen(&dir, counter, &run);
    assert_eq!(verified.origin_acting(), Acting::Person);
    assert_eq!(verified.origin_seat(), None);
}

#[test]
fn a_run_ask_made_of_a_verified_parent_reads_back_as_written_and_a_cut_one_is_refused() {
    let (counter, dir) = (Counter::at(200), private_dir());
    let minter = minter(&counter, &dir);
    let door = DoorClient::new(
        DoorKey::load(dir.path()).unwrap().public(),
        "host-x",
        counter,
    );
    let facts = ConnectionFacts {
        connection: ask().connection,
        peer: peer(),
    };
    let verified = door
        .verify(&facts, Some(&parent_of(&minter, "person:a")))
        .unwrap();
    let ask = Ask {
        audience: HostName::parse("host-x").unwrap(),
        connection: facts.connection,
        delegated: None,
        run: Some(RunOf::new(reference(RUN), verified.parent())),
        word: None,
    };
    let bytes = ask.to_bytes().unwrap();
    assert_eq!(Ask::from_bytes(&bytes), Some(ask));
    assert!(Ask::from_bytes(&bytes[..bytes.len() - 1]).is_none());
    let mut long = bytes;
    long.push(0);
    assert!(Ask::from_bytes(&long).is_none());
}

fn word_of(signed: &Signed) -> Option<String> {
    fs_connection_local_contract::canonical::decode(&signed.bytes)
        .unwrap()
        .word()
        .map(StampedWord::canonical)
}

#[test]
fn a_run_stamp_carries_the_command_of_its_parent_never_the_word_of_the_run_ask() {
    let (counter, dir) = (Counter::at(200), private_dir());
    let minter = minter(&counter, &dir);
    let bound = MintRequest {
        word: Some(StampedWord::parse("files/list").unwrap()),
        ..ai_request()
    };
    let parent = minter.mint(&bound, &Yes).unwrap();
    let other = MintRequest {
        word: Some(StampedWord::parse("groups/delete").unwrap()),
        ..run_ask(RUN)
    };
    let run = minter.mint_run(&other, &parent, &Yes).unwrap();
    assert_eq!(word_of(&run).as_deref(), Some("files/list"));
    let none = minter
        .mint_run(
            &run_ask("urn:uuid:0192f5a0-7b1c-7cde-8f00-0000000000a3"),
            &run,
            &Yes,
        )
        .unwrap();
    assert_eq!(word_of(&none).as_deref(), Some("files/list"));
}

#[test]
fn a_run_under_an_unbound_parent_stays_unbound_even_when_the_run_ask_names_a_word() {
    let (counter, dir) = (Counter::at(200), private_dir());
    let minter = minter(&counter, &dir);
    let parent = minter.mint(&ai_request(), &Yes).unwrap();
    let asked = MintRequest {
        word: Some(StampedWord::parse("files/list").unwrap()),
        ..run_ask(RUN)
    };
    let run = minter.mint_run(&asked, &parent, &Yes).unwrap();
    assert_eq!(word_of(&run), None);
}
