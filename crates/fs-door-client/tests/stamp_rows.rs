//! Conformance rows of the stamp rule (signature, audience, connection, peer, boot, life, equal refusal) over a fake counter and a
//! made-up door key. These rows run in every host.

mod support;

use ed25519_dalek::{Signer, SigningKey};
use fs_connection_local::{ConnectionFacts, Signed};
use fs_connection_local_contract::ConnectionId;
use fs_connection_local_contract::Stamp;
use fs_connection_local_contract::canonical::{DOMAIN_TAG, encode};
use fs_connection_local_contract::names::HostName;
use fs_core_os::PeerFacts;
use fs_core_os::ProcessStart;
use fs_core_time::BootId;
use fs_core_value::CheckedName;
use fs_door_client::{LIFE_CEILING, Reason};
use support::{Counter, client, facts, key, ms, parts, peer, reason, sign};

#[test]
fn s1_a_good_stamp_passes() {
    let counter = Counter::at(200);
    let verified = client(&counter)
        .verify(&facts(), Some(&sign(&key(), parts())))
        .unwrap();
    assert_eq!(verified.stamp().caller().canonical(), "person:a");
}

#[test]
fn s1_a_changed_byte_a_wrong_key_and_a_missing_stamp_are_refused() {
    let counter = Counter::at(200);
    let door = client(&counter);
    let mut tampered = sign(&key(), parts());
    *tampered.bytes.last_mut().unwrap() ^= 1;
    assert_eq!(
        reason(door.verify(&facts(), Some(&tampered))),
        Reason::Signature
    );
    let other = SigningKey::from_bytes(&[8; 32]);
    assert_eq!(
        reason(door.verify(&facts(), Some(&sign(&other, parts())))),
        Reason::Signature
    );
    assert_eq!(reason(door.verify(&facts(), None)), Reason::Missing);
}

#[test]
fn s1_a_signature_without_the_domain_tag_is_refused() {
    let counter = Counter::at(200);
    let bytes = encode(&Stamp::from_parts(parts())).unwrap();
    let bare = Signed {
        signature: key().sign(&bytes).to_bytes(),
        bytes,
    };
    assert_eq!(
        reason(client(&counter).verify(&facts(), Some(&bare))),
        Reason::Signature
    );
}

#[test]
fn s1_signed_bytes_that_are_not_a_stamp_are_unreadable() {
    let counter = Counter::at(200);
    let mut message = DOMAIN_TAG.as_bytes().to_vec();
    message.extend_from_slice(&[9, 9]);
    let junk = Signed {
        bytes: vec![9, 9],
        signature: key().sign(&message).to_bytes(),
    };
    assert_eq!(
        reason(client(&counter).verify(&facts(), Some(&junk))),
        Reason::Unreadable
    );
}

#[test]
fn s3_another_audience_connection_or_peer_is_refused() {
    let counter = Counter::at(200);
    let door = client(&counter);
    let mut other = parts();
    other.audience = HostName::parse("host-y").unwrap();
    assert_eq!(
        reason(door.verify(&facts(), Some(&sign(&key(), other)))),
        Reason::Audience
    );
    let stamp = sign(&key(), parts());
    let wrong_connection = ConnectionFacts {
        connection: ConnectionId::from_bytes([1; 16]),
        ..facts()
    };
    assert_eq!(
        reason(door.verify(&wrong_connection, Some(&stamp))),
        Reason::Connection
    );
    for peer in [
        PeerFacts {
            user: support::user(1001),
            ..peer()
        },
        PeerFacts { pid: 43, ..peer() },
        PeerFacts {
            started: ProcessStart::from_raw(6),
            ..peer()
        },
    ] {
        assert_eq!(
            reason(door.verify(&ConnectionFacts { peer, ..facts() }, Some(&stamp))),
            Reason::Peer
        );
    }
}

#[test]
fn s5_another_boot_or_no_counter_is_refused() {
    let counter = Counter::at(200);
    let door = client(&counter);
    let mut other = parts();
    other.boot = BootId::parse("boot-2").unwrap();
    assert_eq!(
        reason(door.verify(&facts(), Some(&sign(&key(), other)))),
        Reason::Boot
    );
    counter.0.lock().unwrap().1 = None;
    assert_eq!(
        reason(door.verify(&facts(), Some(&sign(&key(), parts())))),
        Reason::Boot
    );
}

#[test]
fn s5_a_stamp_is_live_from_issue_to_expiry_on_the_counter() {
    let counter = Counter::at(99);
    let door = client(&counter);
    let stamp = sign(&key(), parts());
    assert_eq!(
        reason(door.verify(&facts(), Some(&stamp))),
        Reason::NotYetIssued
    );
    counter.set(100);
    assert!(door.verify(&facts(), Some(&stamp)).is_ok());
    counter.set(399);
    assert!(door.verify(&facts(), Some(&stamp)).is_ok());
    counter.set(400);
    assert_eq!(reason(door.verify(&facts(), Some(&stamp))), Reason::Expired);
}

#[test]
fn s5_a_life_past_the_ceiling_is_refused() {
    let counter = Counter::at(200);
    let mut long = parts();
    long.expiry = ms(100_000 + u64::try_from(LIFE_CEILING.as_millis()).unwrap() + 1);
    assert_eq!(
        reason(client(&counter).verify(&facts(), Some(&sign(&key(), long.clone())))),
        Reason::TooLong
    );
    long.expiry = ms(100_000 + u64::try_from(LIFE_CEILING.as_millis()).unwrap());
    assert!(
        client(&counter)
            .verify(&facts(), Some(&sign(&key(), long.clone())))
            .is_ok()
    );
}

#[test]
fn s9_every_failure_gives_the_same_refusal_text() {
    let counter = Counter::at(200);
    let door = client(&counter);
    let mut other = parts();
    other.audience = HostName::parse("host-y").unwrap();
    let texts: Vec<String> = [
        door.verify(&facts(), None).unwrap_err(),
        door.verify(
            &facts(),
            Some(&sign(&SigningKey::from_bytes(&[8; 32]), parts())),
        )
        .unwrap_err(),
        door.verify(&facts(), Some(&sign(&key(), other)))
            .unwrap_err(),
    ]
    .iter()
    .flat_map(|refused| [refused.to_string(), format!("{refused:?}")])
    .collect();
    assert!(
        texts
            .chunks(2)
            .all(|pair| pair[0] == "refused" && pair[1] == "Refused")
    );
}
