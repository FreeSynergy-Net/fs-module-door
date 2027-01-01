//! Rows of the policy of `verify_detached`: the window and the clock, the expiry of a signature, the versions, the curves and the
//! revocation of a primary.
//!
//! Pattern: Test rows (the document of the policy).

use std::time::Duration;

use super::support::{CONTENT, PACKAGE, file, key_a, key_line, keys, limits, now, print, sig};
use crate::{Limits, Reason, verify_detached};

fn reason<T>(result: Result<T, crate::Refused>) -> Reason {
    result.err().expect("must be refused").audit_reason()
}

#[test]
fn a_clock_after_the_end_of_the_window_is_refused_unless_the_grace_allows_it() {
    // the key ended a second ago, the signature was made before: a key that leaked after its end cannot sign a back-dated file
    let end = now().millis() - 1000;
    let ended = keys(&key_line("a", print("a"), "package", 0, Some(end)));
    let refused = verify_detached(file(CONTENT), &sig("a"), &ended, PACKAGE, now(), limits());
    assert_eq!(reason(refused), Reason::Window);
    let grace = Limits {
        grace_after_end: Duration::from_secs(3600),
        ..limits()
    };
    assert!(verify_detached(file(CONTENT), &sig("a"), &ended, PACKAGE, now(), grace).is_ok());
}

#[test]
fn a_signature_that_has_expired_is_refused() {
    let refused = verify_detached(
        file(CONTENT),
        &sig("a-expired"),
        &key_a(),
        PACKAGE,
        now(),
        limits(),
    );
    assert_eq!(reason(refused), Reason::Window);
}

#[test]
fn only_signature_versions_four_and_six_are_read() {
    // the version byte of the packet is the third byte; version 3 and 5 are another layout and are refused whatever the rest says
    for version in [2_u8, 3, 5, 7] {
        let mut bytes = sig("a");
        bytes[2] = version;
        assert!(
            verify_detached(file(CONTENT), &bytes, &key_a(), PACKAGE, now(), limits()).is_err(),
            "{version}"
        );
    }
}

#[test]
fn ecdsa_is_accepted_on_the_nist_curves_only() {
    let nist = keys(&key_line("e", print("e"), "package", 0, None));
    assert!(verify_detached(file(CONTENT), &sig("e"), &nist, PACKAGE, now(), limits()).is_ok());
    let koblitz = keys(&key_line("d", print("d"), "package", 0, None));
    let refused = verify_detached(file(CONTENT), &sig("d"), &koblitz, PACKAGE, now(), limits());
    assert_eq!(reason(refused), Reason::Floor);
}

#[test]
fn revoking_the_primary_revokes_a_pinned_subkey_too() {
    let text = format!(
        "{}revoked {}\n",
        key_line("a", print("sub"), "package", 0, None),
        print("a")
    );
    let refused = verify_detached(
        file(CONTENT),
        &sig("sub"),
        &keys(&text),
        PACKAGE,
        now(),
        limits(),
    );
    assert_eq!(reason(refused), Reason::Revoked);
}

#[test]
fn a_signature_dated_ahead_of_the_clock_is_refused() {
    // the clock says 1970: the signature of today is dated far ahead of it
    let early = fs_core_time::Utc::from_millis(0);
    let refused = verify_detached(file(CONTENT), &sig("a"), &key_a(), PACKAGE, early, limits());
    assert_eq!(reason(refused), Reason::Window);
}

#[test]
fn a_huge_grace_is_cut_to_the_compiled_ceiling() {
    // the key ended just now (the signature was made inside the window) and the clock reads ten days later: a grace of a hundred years
    // is cut to seven days, so the clock check still refuses
    let ended = keys(&key_line(
        "a",
        print("a"),
        "package",
        0,
        Some(now().millis()),
    ));
    let later = fs_core_time::Utc::from_millis(now().millis() + 10 * 24 * 3600 * 1000);
    let huge = Limits {
        grace_after_end: Duration::from_hours(100 * 365 * 24),
        ..limits()
    };
    assert_eq!(
        reason(verify_detached(
            file(CONTENT),
            &sig("a"),
            &ended,
            PACKAGE,
            later,
            huge
        )),
        Reason::Window
    );
    let week = Limits {
        grace_after_end: Duration::from_hours(7 * 24),
        ..limits()
    };
    let soon = fs_core_time::Utc::from_millis(now().millis() + 3 * 24 * 3600 * 1000);
    assert!(verify_detached(file(CONTENT), &sig("a"), &ended, PACKAGE, soon, week).is_ok());
}
