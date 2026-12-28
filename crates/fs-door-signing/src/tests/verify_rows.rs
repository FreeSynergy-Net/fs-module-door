//! Rows of `verify_detached`: a good signature passes; everything else is the ONE refusal, with its reason only in the audit.
//!
//! Pattern: Test rows (the document of what the verifier refuses).

use std::io::{Read, Seek, SeekFrom};

use sha2::Digest as _;
use std::time::Duration;

use super::support::{CONTENT, PACKAGE, file, key_a, key_line, keys, limits, now, print, sig};
use crate::{Limits, Reason, Role, verify_detached};

fn reason<T>(result: Result<T, crate::Refused>) -> Reason {
    result.err().expect("must be refused").audit_reason()
}

#[test]
fn a_good_signature_passes_and_the_proof_hands_on_the_handle_at_its_start() {
    let verified =
        verify_detached(file(CONTENT), &sig("a"), &key_a(), PACKAGE, now(), limits()).unwrap();
    assert_eq!(verified.fingerprint(), print("a"));
    assert_eq!(verified.role(), Role::Package);
    assert_eq!(verified.length(), CONTENT.len() as u64);
    // the digest is the SHA-256 of exactly the bytes that were hashed for the signature
    let expected: [u8; 32] = sha2::Sha256::digest(CONTENT).into();
    assert_eq!(verified.digest(), &expected);
    let mut handle = verified.into_reader();
    assert_eq!(handle.stream_position().unwrap(), 0);
    let mut back = Vec::new();
    handle.read_to_end(&mut back).unwrap();
    assert_eq!(back, CONTENT);
}

#[test]
fn a_changed_byte_a_cut_and_an_extension_of_the_content_are_refused() {
    let mut changed = CONTENT.to_vec();
    changed[3] ^= 1;
    for content in [
        changed,
        CONTENT[..CONTENT.len() - 1].to_vec(),
        [CONTENT, b"x"].concat(),
    ] {
        let refused = verify_detached(
            file(&content),
            &sig("a"),
            &key_a(),
            PACKAGE,
            now(),
            limits(),
        );
        assert_eq!(reason(refused), Reason::Signature);
    }
}

#[test]
fn a_signature_of_a_key_that_is_not_listed_is_refused() {
    let refused = verify_detached(file(CONTENT), &sig("b"), &key_a(), PACKAGE, now(), limits());
    assert_eq!(reason(refused), Reason::UnknownKey);
}

#[test]
fn a_key_of_another_role_is_refused() {
    let catalog = keys(&key_line("a", print("a"), "catalog", 0, None));
    let refused = verify_detached(file(CONTENT), &sig("a"), &catalog, PACKAGE, now(), limits());
    assert_eq!(reason(refused), Reason::Role);
    assert!(
        verify_detached(
            file(CONTENT),
            &sig("a"),
            &catalog,
            Role::Catalog,
            now(),
            limits()
        )
        .is_ok()
    );
}

#[test]
fn a_signature_outside_the_window_of_the_key_is_refused() {
    let ended = keys(&key_line("a", print("a"), "package", 0, Some(1000)));
    let not_yet = keys(&key_line("a", print("a"), "package", i64::MAX / 4, None));
    for window in [ended, not_yet] {
        let refused = verify_detached(file(CONTENT), &sig("a"), &window, PACKAGE, now(), limits());
        assert_eq!(reason(refused), Reason::Window);
    }
}

#[test]
fn a_revoked_key_is_refused_even_when_it_is_listed() {
    let text = format!(
        "{}revoked {}\n",
        key_line("a", print("a"), "package", 0, None),
        print("a")
    );
    let refused = verify_detached(
        file(CONTENT),
        &sig("a"),
        &keys(&text),
        PACKAGE,
        now(),
        limits(),
    );
    assert_eq!(reason(refused), Reason::Revoked);
}

#[test]
fn an_empty_key_list_refuses_everything() {
    let refused = verify_detached(
        file(CONTENT),
        &sig("a"),
        &keys(""),
        PACKAGE,
        now(),
        limits(),
    );
    assert_eq!(reason(refused), Reason::NoKeys);
}

#[test]
fn a_clock_behind_the_latest_time_seen_is_refused() {
    let text = format!(
        "latest-seen {}\n{}",
        i64::MAX / 4,
        key_line("a", print("a"), "package", 0, None)
    );
    let refused = verify_detached(
        file(CONTENT),
        &sig("a"),
        &keys(&text),
        PACKAGE,
        now(),
        limits(),
    );
    assert_eq!(reason(refused), Reason::ClockBehind);
}

#[test]
fn a_sha1_signature_and_a_small_rsa_key_are_under_the_floor() {
    let refused = verify_detached(
        file(CONTENT),
        &sig("a-sha1"),
        &key_a(),
        PACKAGE,
        now(),
        limits(),
    );
    assert_eq!(reason(refused), Reason::Floor);
    let rsa = keys(&key_line("c", print("c"), "package", 0, None));
    let refused = verify_detached(file(CONTENT), &sig("c"), &rsa, PACKAGE, now(), limits());
    assert_eq!(reason(refused), Reason::Floor);
}

#[test]
fn only_the_binary_signature_type_counts() {
    // a detached signature of the TEXT type (0x01) hashes the content with normalised line ends: refused whatever else holds
    let refused = verify_detached(
        file(CONTENT),
        &sig("a-text"),
        &key_a(),
        PACKAGE,
        now(),
        limits(),
    );
    assert_eq!(reason(refused), Reason::SignatureKind);
}

#[test]
fn the_refusal_never_shows_its_reason_in_display_or_debug() {
    let refused = verify_detached(file(CONTENT), &sig("b"), &key_a(), PACKAGE, now(), limits())
        .err()
        .unwrap();
    for text in [format!("{refused}"), format!("{refused:?}")] {
        assert!(
            !text.to_lowercase().contains("key") && !text.contains("Unknown"),
            "{text}"
        );
    }
}

#[test]
fn a_subkey_counts_only_when_the_subkey_itself_is_pinned() {
    // the signature was made by the signing subkey of key a; pinning the PRIMARY must not trust it
    let primary_only = key_a();
    let refused = verify_detached(
        file(CONTENT),
        &sig("sub"),
        &primary_only,
        PACKAGE,
        now(),
        limits(),
    );
    assert_eq!(reason(refused), Reason::UnknownKey);
    let subkey = keys(&key_line("a", print("sub"), "package", 0, None));
    let verified = verify_detached(
        file(CONTENT),
        &sig("sub"),
        &subkey,
        PACKAGE,
        now(),
        limits(),
    )
    .unwrap();
    assert_eq!(verified.fingerprint(), print("sub"));
    // and the pinned subkey does not make the primary's own signatures count
    let refused = verify_detached(file(CONTENT), &sig("a"), &subkey, PACKAGE, now(), limits());
    assert_eq!(reason(refused), Reason::UnknownKey);
}

#[test]
fn content_over_the_bound_is_refused() {
    let small = Limits {
        content: 10,
        ..limits()
    };
    let refused = verify_detached(file(CONTENT), &sig("a"), &key_a(), PACKAGE, now(), small);
    assert_eq!(reason(refused), Reason::TooLarge);
}

#[test]
fn a_stalled_read_is_refused_at_the_deadline() {
    struct Slow(std::io::Cursor<Vec<u8>>);
    impl Read for Slow {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            std::thread::sleep(Duration::from_millis(15));
            let one = buf.len().min(1);
            self.0.read(&mut buf[..one])
        }
    }
    impl Seek for Slow {
        fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
            self.0.seek(to)
        }
    }
    let quick = Limits {
        read_time: Duration::from_millis(40),
        ..limits()
    };
    let slow = Slow(file(CONTENT));
    let refused = verify_detached(slow, &sig("a"), &key_a(), PACKAGE, now(), quick);
    assert_eq!(reason(refused), Reason::Read);
}
