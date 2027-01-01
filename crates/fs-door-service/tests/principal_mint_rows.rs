//! Rows of the principal of a minted stamp: it comes from the door's own records, never from the ask. A person acting alone is its
//! own principal, a delegated stamp's principal is the person acted for, and an AI, machine or run without a record, or with a
//! record that is not a person, gets NO stamp (never a guessed person); a run is never made by `mint`.

#![cfg(unix)]

mod support;

use fs_connection_local::ConnectionFacts;
use fs_connection_local_contract::Acting;
use fs_core_value::{PartyKind, PersonRef, Reference};
use fs_door_client::DoorClient;
use fs_door_service::{Declined, DoorKey, MintError, MintRequest};
use support::{Counter, Yes, ask, minter, peer, private_dir};

fn reference(text: &str) -> Reference {
    Reference::parse(text).unwrap()
}

fn record(id: &str, kind: PartyKind) -> PersonRef {
    PersonRef {
        id: reference(id),
        kind,
        frozen_copy: None,
    }
}

fn ai(principal: Option<PersonRef>) -> MintRequest {
    MintRequest {
        caller: reference("urn:uuid:0192f5a0-7b1c-7cde-8f00-123456789abd"),
        acting: Acting::Ai,
        principal,
        ..ask()
    }
}

/// Mints and reads the stamp back through the door client of that connection, the way a host sees it.
fn minted(request: &MintRequest) -> Result<Reference, MintError> {
    let (counter, dir) = (Counter::at(200), private_dir());
    let signed = minter(&counter, &dir).mint(request, &Yes)?;
    let door = DoorClient::new(
        DoorKey::load(dir.path()).unwrap().public(),
        "host-x",
        counter,
    );
    let facts = ConnectionFacts {
        connection: request.connection,
        peer: peer(),
    };
    Ok(door
        .verify(&facts, Some(&signed))
        .unwrap()
        .principal()
        .clone())
}

#[test]
fn a_person_acting_alone_is_its_own_principal() {
    assert_eq!(minted(&ask()).unwrap(), reference("person:a"));
}

#[test]
fn a_delegated_stamp_of_an_ai_whose_record_names_that_person_has_it_as_principal() {
    let request = MintRequest {
        delegated: Some(reference("person:b")),
        ..ai(Some(record("person:b", PartyKind::Person)))
    };
    assert_eq!(minted(&request).unwrap(), reference("person:b"));
}

#[test]
fn an_ai_whose_record_says_alice_cannot_ask_for_bob() {
    let request = MintRequest {
        delegated: Some(reference("person:bob")),
        ..ai(Some(record("person:alice", PartyKind::Person)))
    };
    assert_eq!(
        minted(&request).unwrap_err(),
        MintError::Declined(Declined("principal-conflict"))
    );
}

#[test]
fn an_ask_to_act_for_a_person_without_any_record_gets_no_stamp() {
    let request = MintRequest {
        delegated: Some(reference("person:b")),
        ..ai(None)
    };
    assert_eq!(
        minted(&request).unwrap_err(),
        MintError::Declined(Declined("principal-missing"))
    );
}

#[test]
fn a_person_who_acts_for_another_person_gets_no_stamp() {
    let request = MintRequest {
        delegated: Some(reference("person:b")),
        ..ask()
    };
    assert_eq!(
        minted(&request).unwrap_err(),
        MintError::Declined(Declined("principal-conflict"))
    );
}

#[test]
fn an_ai_takes_the_principal_from_the_record_of_the_door() {
    let request = ai(Some(record("person:c", PartyKind::Person)));
    assert_eq!(minted(&request).unwrap(), reference("person:c"));
}

#[test]
fn an_ai_or_machine_without_a_record_gets_no_stamp() {
    for acting in [Acting::Ai, Acting::Machine] {
        let request = MintRequest { acting, ..ai(None) };
        assert_eq!(
            minted(&request).unwrap_err(),
            MintError::Declined(Declined("principal-missing")),
            "{acting:?}"
        );
    }
}

#[test]
fn a_record_that_is_not_a_person_is_refused() {
    for kind in [
        PartyKind::Profile,
        PartyKind::Group,
        PartyKind::Organization,
    ] {
        let request = ai(Some(record(
            "urn:uuid:0192f5a0-7b1c-7cde-8f00-123456789abe",
            kind,
        )));
        assert_eq!(
            minted(&request).unwrap_err(),
            MintError::Declined(Declined("principal-not-person"))
        );
    }
}

#[test]
fn a_run_is_never_minted_by_mint_even_with_a_valid_record() {
    // a record naming a person is NOT enough: a run has no origin of its own and exists only through `mint_run` with a verified parent
    let request = MintRequest {
        acting: Acting::Run,
        ..ai(Some(record("person:c", PartyKind::Person)))
    };
    assert_eq!(
        minted(&request).unwrap_err(),
        MintError::Declined(Declined("run-needs-parent"))
    );
}
