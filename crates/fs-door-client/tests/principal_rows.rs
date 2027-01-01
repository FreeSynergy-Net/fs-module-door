//! Rows of the principal rule (the person who gave the order or is accountable): a person acting alone is its own principal,
//! a delegated stamp's principal is the person it acts for, and `Verified` hands the principal to the host. The refusal is
//! the one equal refusal; the cause is only in the audit reason.

mod support;

use fs_connection_local_contract::{Acting, StampParts};
use fs_core_value::Reference;
use fs_door_client::{Reason, Verified};
use support::{Counter, client, facts, key, parts, reason, sign};

fn reference(text: &str) -> Reference {
    Reference::parse(text).unwrap()
}

fn verify(change: impl FnOnce(&mut StampParts)) -> Result<Verified, fs_door_client::Refused> {
    let mut stamp = parts();
    change(&mut stamp);
    client(&Counter::at(200)).verify(&facts(), Some(&sign(&key(), stamp)))
}

#[test]
fn a_person_acting_alone_is_its_own_principal_and_the_host_reads_it() {
    let verified = verify(|_| {}).unwrap();
    assert_eq!(verified.principal(), &reference("person:a"));
    assert_eq!(verified.principal(), verified.stamp().caller());
}

#[test]
fn a_person_whose_principal_is_another_is_refused() {
    let refused = verify(|p| p.principal = reference("person:b"));
    assert_eq!(reason(refused), Reason::Principal);
}

#[test]
fn an_ai_machine_or_run_carries_the_principal_it_was_given() {
    for acting in [Acting::Ai, Acting::Machine, Acting::Run] {
        let verified = verify(|p| {
            p.acting = acting;
            p.origin_acting = if acting == Acting::Run {
                Acting::Machine
            } else {
                acting
            };
            p.caller = reference("urn:uuid:0192f5a0-7b1c-7cde-8f00-123456789abd");
            p.principal = reference("person:b");
        })
        .unwrap();
        assert_eq!(verified.principal(), &reference("person:b"));
        assert_ne!(verified.principal(), verified.stamp().caller());
    }
}

#[test]
fn a_delegated_stamp_must_name_the_person_acted_for_as_principal() {
    let ok = verify(|p| {
        p.acting = Acting::Ai;
        p.origin_acting = Acting::Ai;
        p.delegated = Some(reference("person:b"));
        p.principal = reference("person:b");
    });
    assert!(ok.is_ok());
    let other = verify(|p| {
        p.acting = Acting::Ai;
        p.origin_acting = Acting::Ai;
        p.delegated = Some(reference("person:b"));
        p.principal = reference("person:c");
    });
    assert_eq!(reason(other), Reason::Principal);
    // a person who acts for another person is refused too: it cannot be both its own principal and the other's
    let person_for_other = verify(|p| {
        p.delegated = Some(reference("person:b"));
        p.principal = reference("person:b");
    });
    assert_eq!(reason(person_for_other), Reason::Principal);
}

#[test]
fn an_ai_machine_or_run_that_is_its_own_principal_is_refused() {
    for acting in [Acting::Ai, Acting::Machine, Acting::Run] {
        let refused = verify(|p| {
            p.acting = acting;
            p.origin_acting = if acting == Acting::Run {
                Acting::Machine
            } else {
                acting
            };
            p.principal = p.caller.clone();
        });
        assert_eq!(reason(refused), Reason::Principal, "{acting:?}");
    }
}
