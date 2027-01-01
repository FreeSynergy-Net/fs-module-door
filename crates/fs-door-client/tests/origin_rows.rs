//! Rows of the origin of a stamp (the kind and the seat of the actor that started the chain): a stamp that is not a run is its
//! own origin, a run keeps the origin of its first actor, and `Verified` hands both to the host, which reads THEM (not `acting`)
//! for the AI mark and the AI ceiling. A run that copied the origin of ITS parent is checked by the door, not here: the client
//! sees one stamp.

mod support;

use fs_connection_local_contract::names::ParticipantName;
use fs_connection_local_contract::{Acting, StampParts};
use fs_core_value::{CheckedName as _, Reference};
use fs_door_client::{Reason, Verified};
use support::{Counter, client, facts, key, parts, reason, sign};

fn reference(text: &str) -> Reference {
    Reference::parse(text).unwrap()
}

fn seat(name: &str) -> ParticipantName {
    ParticipantName::parse(name).unwrap()
}

fn verify(change: impl FnOnce(&mut StampParts)) -> Result<Verified, fs_door_client::Refused> {
    let mut stamp = parts();
    change(&mut stamp);
    client(&Counter::at(200)).verify(&facts(), Some(&sign(&key(), stamp)))
}

fn ai(p: &mut StampParts) {
    p.acting = Acting::Ai;
    p.origin_acting = Acting::Ai;
    p.seat = Some(seat("claude-1"));
    p.origin_seat = Some(seat("claude-1"));
    p.caller = reference("urn:uuid:0192f5a0-7b1c-7cde-8f00-123456789abd");
    p.principal = reference("person:b");
}

#[test]
fn a_stamp_that_is_not_a_run_is_its_own_origin_and_the_host_reads_it() {
    let verified = verify(ai).unwrap();
    assert_eq!(verified.origin_acting(), Acting::Ai);
    assert_eq!(verified.origin_seat(), Some(&seat("claude-1")));
}

#[test]
fn a_stamp_that_is_not_a_run_but_has_another_origin_kind_is_refused() {
    // a person's stamp that says its origin is an AI, and an AI's stamp that says its origin is a person
    assert_eq!(
        reason(verify(|p| p.origin_acting = Acting::Ai)),
        Reason::Origin
    );
    assert_eq!(
        reason(verify(|p| {
            ai(p);
            p.origin_acting = Acting::Person;
        })),
        Reason::Origin
    );
}

#[test]
fn a_stamp_that_is_not_a_run_but_has_another_origin_seat_is_refused() {
    assert_eq!(
        reason(verify(|p| {
            ai(p);
            p.origin_seat = Some(seat("claude-2"));
        })),
        Reason::Origin
    );
    assert_eq!(
        reason(verify(|p| {
            ai(p);
            p.origin_seat = None;
        })),
        Reason::Origin
    );
}

#[test]
fn a_run_keeps_the_origin_of_its_first_actor_and_says_run_only_as_its_own_acting() {
    let verified = verify(|p| {
        ai(p);
        p.acting = Acting::Run;
        p.caller = reference("urn:uuid:0192f5a0-7b1c-7cde-8f00-0000000000a1");
        p.seat = Some(seat("host-x"));
    })
    .unwrap();
    assert_eq!(verified.stamp().acting(), Acting::Run);
    assert_eq!(verified.origin_acting(), Acting::Ai);
    assert_eq!(verified.origin_seat(), Some(&seat("claude-1")));
}

#[test]
fn a_person_origin_does_not_make_a_run_a_person() {
    let verified = verify(|p| {
        p.acting = Acting::Run;
        p.caller = reference("urn:uuid:0192f5a0-7b1c-7cde-8f00-0000000000a1");
    })
    .unwrap();
    assert_eq!(verified.origin_acting(), Acting::Person);
    assert_ne!(verified.stamp().acting(), Acting::Person);
}
