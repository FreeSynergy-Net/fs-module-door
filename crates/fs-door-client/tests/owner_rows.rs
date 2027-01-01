//! Rows of the owner-only rule: only the owner, acting as a person for themselves, passes.

mod support;

use fs_connection_local_contract::Acting;
use fs_connection_local_contract::StampParts;
use fs_core_value::Reference;
use fs_door_client::{OwnerRule, Reason, Verified};
use support::{Counter, client, facts, key, parts, reason, sign};

fn owner() -> Reference {
    Reference::parse("person:a").unwrap()
}

fn verified(change: impl FnOnce(&mut StampParts)) -> Verified {
    let mut stamp = parts();
    change(&mut stamp);
    client(&Counter::at(200))
        .verify(&facts(), Some(&sign(&key(), stamp)))
        .unwrap()
}

#[test]
fn the_owner_acting_as_a_person_passes() {
    assert!(OwnerRule::new(owner()).check(&verified(|_| {})).is_ok());
}

#[test]
fn another_person_is_refused() {
    let other = verified(|p| {
        p.caller = Reference::parse("person:b").unwrap();
        p.principal = Reference::parse("person:b").unwrap();
    });
    assert_eq!(
        reason(OwnerRule::new(owner()).check(&other)),
        Reason::NotOwner
    );
}

#[test]
fn the_owner_as_an_ai_a_machine_or_a_run_is_refused() {
    for acting in [Acting::Ai, Acting::Machine, Acting::Run] {
        let call = verified(|p| {
            p.acting = acting;
            p.origin_acting = if acting == Acting::Run {
                Acting::Machine
            } else {
                acting
            };
            p.principal = Reference::parse("person:z").unwrap();
        });
        assert_eq!(
            reason(OwnerRule::new(owner()).check(&call)),
            Reason::NotOwner,
            "{acting:?}"
        );
    }
}

#[test]
fn a_stamp_that_acts_for_someone_else_is_refused_even_for_the_owner() {
    let call = verified(|p| {
        p.acting = Acting::Ai;
        p.origin_acting = Acting::Ai;
        p.delegated = Some(Reference::parse("person:b").unwrap());
        p.principal = Reference::parse("person:b").unwrap();
    });
    assert_eq!(
        reason(OwnerRule::new(owner()).check(&call)),
        Reason::NotOwner
    );
    // And the other way round: a stamp of someone else that names the owner as the subject is not the owner either.
    let call = verified(|p| {
        p.acting = Acting::Ai;
        p.origin_acting = Acting::Ai;
        p.caller = Reference::parse("person:b").unwrap();
        p.delegated = Some(owner());
        p.principal = owner();
    });
    assert_eq!(
        reason(OwnerRule::new(owner()).check(&call)),
        Reason::NotOwner
    );
}

#[test]
fn the_refusal_text_is_the_same_as_every_other_refusal() {
    let other = verified(|p| {
        p.caller = Reference::parse("person:b").unwrap();
        p.principal = Reference::parse("person:b").unwrap();
    });
    let refused = OwnerRule::new(owner()).check(&other).unwrap_err();
    assert_eq!(
        (refused.to_string(), format!("{refused:?}")),
        ("refused".to_owned(), "Refused".to_owned())
    );
}
