//! Conformance rows of the rights epoch (S6): only a door-signed, fresh event of this boot moves the epoch or the freshness.

mod support;

use ed25519_dalek::{Signer, SigningKey};
use fs_core_time::BootId;
use fs_door_client::{EPOCH_DOMAIN_TAG, LIFE_CEILING, Reason, SignedEpoch, epoch_bytes};
use support::{Counter, client, facts, key, ms, parts, reason, sign};

fn event(with: &SigningKey, boot: &str, epoch: u64, issued_secs: u64) -> SignedEpoch {
    let bytes = epoch_bytes(&BootId::parse(boot).unwrap(), epoch, ms(issued_secs * 1000)).unwrap();
    let mut message = EPOCH_DOMAIN_TAG.as_bytes().to_vec();
    message.extend_from_slice(&bytes);
    SignedEpoch {
        bytes,
        signature: with.sign(&message).to_bytes(),
    }
}

#[test]
fn a_silent_client_refuses_writes_and_a_fresh_event_opens_them() {
    let counter = Counter::at(200);
    let door = client(&counter);
    let stamp = sign(&key(), parts()); // epoch 3
    assert!(
        !door
            .verify(&facts(), Some(&stamp))
            .unwrap()
            .writes_allowed()
    );
    door.hear_epoch(&event(&key(), "boot-1", 3, 190)).unwrap();
    assert!(
        door.verify(&facts(), Some(&stamp))
            .unwrap()
            .writes_allowed()
    );
}

#[test]
fn a_newer_epoch_retires_the_older_stamp_and_an_older_event_never_lowers_it() {
    let counter = Counter::at(200);
    let door = client(&counter);
    let stamp = sign(&key(), parts());
    door.hear_epoch(&event(&key(), "boot-1", 4, 190)).unwrap();
    door.hear_epoch(&event(&key(), "boot-1", 2, 195)).unwrap();
    assert_eq!(reason(door.verify(&facts(), Some(&stamp))), Reason::Epoch);
}

#[test]
fn writes_close_again_after_a_silence_longer_than_the_ceiling() {
    let counter = Counter::at(200);
    let door = client(&counter);
    door.hear_epoch(&event(&key(), "boot-1", 3, 190)).unwrap();
    let silent = 190 + LIFE_CEILING.as_secs() + 1;
    counter.set(silent);
    let mut later = parts();
    later.issued = ms((silent - 1) * 1000);
    later.expiry = ms((silent + 60) * 1000);
    assert!(
        !door
            .verify(&facts(), Some(&sign(&key(), later)))
            .unwrap()
            .writes_allowed()
    );
}

#[test]
fn an_unsigned_or_wrongly_signed_event_changes_neither_epoch_nor_freshness() {
    let counter = Counter::at(200);
    let door = client(&counter);
    let stamp = sign(&key(), parts());
    let other = SigningKey::from_bytes(&[8; 32]);
    assert_eq!(
        reason(door.hear_epoch(&event(&other, "boot-1", 9, 199))),
        Reason::Signature
    );
    let mut tampered = event(&key(), "boot-1", 9, 199);
    *tampered.bytes.last_mut().unwrap() ^= 1;
    assert_eq!(reason(door.hear_epoch(&tampered)), Reason::Signature);
    // A stamp signature is not an epoch signature (the domain tags differ).
    let as_stamp = sign(&key(), parts());
    let crossed = SignedEpoch {
        bytes: as_stamp.bytes,
        signature: as_stamp.signature,
    };
    assert_eq!(reason(door.hear_epoch(&crossed)), Reason::Signature);
    let verified = door.verify(&facts(), Some(&stamp)).unwrap();
    assert!(
        !verified.writes_allowed(),
        "nothing was believed, so nothing is fresh"
    );
}

#[test]
fn an_event_of_another_boot_a_future_one_an_old_one_or_garbage_is_refused() {
    let counter = Counter::at(2000);
    let door = client(&counter);
    assert_eq!(
        reason(door.hear_epoch(&event(&key(), "boot-2", 3, 1990))),
        Reason::Boot
    );
    assert_eq!(
        reason(door.hear_epoch(&event(&key(), "boot-1", 3, 2001))),
        Reason::NotYetIssued
    );
    assert_eq!(
        reason(door.hear_epoch(&event(
            &key(),
            "boot-1",
            3,
            2000 - LIFE_CEILING.as_secs() - 1
        ))),
        Reason::Expired
    );
    let mut message = EPOCH_DOMAIN_TAG.as_bytes().to_vec();
    message.extend_from_slice(&[1, 0, 0]);
    let junk = SignedEpoch {
        bytes: vec![1, 0, 0],
        signature: key().sign(&message).to_bytes(),
    };
    assert_eq!(reason(door.hear_epoch(&junk)), Reason::Unreadable);
}

#[test]
fn a_replayed_old_event_cannot_keep_writes_open() {
    let counter = Counter::at(200);
    let door = client(&counter);
    let old = event(&key(), "boot-1", 3, 190);
    door.hear_epoch(&old).unwrap();
    counter.set(190 + LIFE_CEILING.as_secs() + 1);
    assert_eq!(reason(door.hear_epoch(&old)), Reason::Expired);
}

#[test]
fn an_older_event_of_the_same_epoch_never_lowers_the_freshness() {
    let counter = Counter::at(200);
    let door = client(&counter);
    door.hear_epoch(&event(&key(), "boot-1", 3, 195)).unwrap();
    door.hear_epoch(&event(&key(), "boot-1", 3, 150)).unwrap();
    let now = 150 + LIFE_CEILING.as_secs() + 1;
    counter.set(now);
    let mut stamp = parts();
    stamp.issued = ms((now - 1) * 1000);
    stamp.expiry = ms((now + 60) * 1000);
    assert!(
        door.verify(&facts(), Some(&sign(&key(), stamp)))
            .unwrap()
            .writes_allowed()
    );
}

#[test]
fn a_write_grant_exists_only_while_writes_are_open() {
    let counter = Counter::at(200);
    let door = client(&counter);
    let stamp = sign(&key(), parts());
    let silent = door.verify(&facts(), Some(&stamp)).unwrap();
    assert_eq!(reason(silent.write()), Reason::WritesStopped);
    door.hear_epoch(&event(&key(), "boot-1", 3, 190)).unwrap();
    let open = door.verify(&facts(), Some(&stamp)).unwrap();
    assert!(open.write().is_ok());
    assert_eq!(open.write().unwrap().call().stamp().rights_epoch(), 3);
    // Silence past the ceiling closes it again.
    let later = 190 + LIFE_CEILING.as_secs() + 1;
    counter.set(later);
    let mut fresh = parts();
    fresh.issued = ms((later - 1) * 1000);
    fresh.expiry = ms((later + 60) * 1000);
    let closed = door.verify(&facts(), Some(&sign(&key(), fresh))).unwrap();
    assert_eq!(reason(closed.write()), Reason::WritesStopped);
}
