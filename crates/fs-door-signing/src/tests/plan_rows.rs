//! Rows of the plan verifier: a plan passes only when the pinned `plan` key signed it AND it names the id that was asked for;
//! everything else is the ONE refusal, with its reason only in the audit.
//!
//! Pattern: Test rows (fixtures made with the real `GnuPG` by tests/data/make-plan-fixtures.sh: made-up key, never a real one).

use fs_core_os::PlanId;

use super::support::{file, hex_of, keys, now};
use crate::{KeyPlanVerifier, MAX_PLAN, PlanVerifier, Reason, TrustedKeys};
use std::time::Duration;

const OK_PLAN: &[u8] = include_bytes!("../../tests/data/plan-ok.bin");
const OTHER_PLAN: &[u8] = include_bytes!("../../tests/data/plan-other.bin");
const OK_SIG: &str = include_str!("../../tests/data/plan-ok.sig.hex");
const OTHER_SIG: &str = include_str!("../../tests/data/plan-other.sig.hex");
const LATE_PLAN: &[u8] = include_bytes!("../../tests/data/plan-late.bin");
const LATE_SIG: &str = include_str!("../../tests/data/plan-late.sig.hex");
const KEY_P: &str = include_str!("../../tests/data/key-p.pub.hex");
const PRINT_P: &str = include_str!("../../tests/data/plan-p.fingerprint");

fn id_ok() -> PlanId {
    PlanId::of_plan(OK_PLAN)
}

fn id_other() -> PlanId {
    PlanId::of_plan(OTHER_PLAN)
}

fn keys_for(role: &str) -> TrustedKeys {
    keys(&format!(
        "key {role} {} 0 - {}\n",
        PRINT_P.trim(),
        KEY_P.trim()
    ))
}

fn verifier() -> KeyPlanVerifier {
    KeyPlanVerifier::new(keys_for("plan"), Duration::ZERO)
}

fn reason<T>(result: Result<T, crate::Refused>) -> Reason {
    result.err().expect("must be refused").audit_reason()
}

#[test]
fn a_plan_signed_by_the_plan_key_that_names_the_asked_id_passes_with_its_exact_bytes() {
    let verified = verifier()
        .verify(&id_ok(), file(OK_PLAN), &hex_of(OK_SIG), now())
        .unwrap();
    assert_eq!(verified.bytes(), OK_PLAN);
    assert_eq!(verified.id(), id_ok());
    assert_eq!(verified.fingerprint(), PRINT_P.trim());
}

#[test]
fn a_validly_signed_plan_of_another_install_is_refused_under_this_id() {
    // the signature is good, the digest of the plan is the other id: a replay under the id of another install
    assert_eq!(
        reason(verifier().verify(&id_ok(), file(OTHER_PLAN), &hex_of(OTHER_SIG), now())),
        Reason::PlanId
    );
    // and the same plan passes under its own id
    assert!(
        verifier()
            .verify(&id_other(), file(OTHER_PLAN), &hex_of(OTHER_SIG), now())
            .is_ok()
    );
}

#[test]
fn a_plan_with_the_signature_of_another_plan_is_refused() {
    assert_eq!(
        reason(verifier().verify(&id_ok(), file(OK_PLAN), &hex_of(OTHER_SIG), now())),
        Reason::Signature
    );
}

#[test]
fn a_key_of_another_role_cannot_sign_a_plan() {
    let other = KeyPlanVerifier::new(keys_for("package"), Duration::ZERO);
    assert_eq!(
        reason(other.verify(&id_ok(), file(OK_PLAN), &hex_of(OK_SIG), now())),
        Reason::Role
    );
}

#[test]
fn a_plan_over_the_bound_is_refused_before_anything_is_trusted() {
    let big = vec![b'x'; usize::try_from(MAX_PLAN).unwrap() + 1];
    assert_eq!(
        reason(verifier().verify(&id_ok(), file(&big), &hex_of(OK_SIG), now())),
        Reason::TooLarge
    );
}

#[test]
fn the_id_is_the_digest_of_the_bytes_so_no_key_of_the_file_names_it() {
    // any plan passes under the digest of its own bytes and under nothing else
    assert!(
        verifier()
            .verify(
                &PlanId::of_plan(LATE_PLAN),
                file(LATE_PLAN),
                &hex_of(LATE_SIG),
                now()
            )
            .is_ok()
    );
    assert_eq!(
        reason(verifier().verify(&id_ok(), file(LATE_PLAN), &hex_of(LATE_SIG), now())),
        Reason::PlanId
    );
    // an id that is some other digest is refused, whatever the file says
    let literal = PlanId::from_hex(&"00112233".repeat(8)).unwrap();
    assert_eq!(
        reason(verifier().verify(&literal, file(OK_PLAN), &hex_of(OK_SIG), now())),
        Reason::PlanId
    );
}

#[test]
fn the_shell_of_the_fixture_script_and_the_os_part_make_the_same_id() {
    // `make-plan-fixtures.sh` writes the id with sha256sum over the domain word, a zero byte and the bytes
    assert_eq!(
        PlanId::of_plan(OK_PLAN).to_hex(),
        include_str!("../../tests/data/plan-ok.id").trim()
    );
    assert_eq!(
        PlanId::of_plan(OTHER_PLAN).to_hex(),
        include_str!("../../tests/data/plan-other.id").trim()
    );
}

#[test]
fn the_id_of_two_different_plans_differs_and_the_id_of_the_same_bytes_is_the_same() {
    assert_ne!(PlanId::of_plan(OK_PLAN), PlanId::of_plan(OTHER_PLAN));
    assert_eq!(PlanId::of_plan(OK_PLAN), PlanId::of_plan(OK_PLAN));
}

#[test]
fn a_plan_changed_after_it_was_signed_is_refused() {
    let mut changed = b"comment\n".to_vec();
    changed.extend_from_slice(OK_PLAN);
    assert_eq!(
        reason(verifier().verify(&id_ok(), file(&changed), &hex_of(OK_SIG), now())),
        Reason::Signature
    );
}

fn pins_text(key_line: &str, extra: &str) -> TrustedKeys {
    keys(&format!("{extra}{key_line}"))
}

fn plan_line(role: &str, before: i64, after: &str) -> String {
    format!(
        "key {role} {} {before} {after} {}\n",
        PRINT_P.trim(),
        KEY_P.trim()
    )
}

#[test]
fn a_key_is_pinned_for_a_role_only_inside_its_window_when_not_revoked_and_when_the_clock_is_believable()
 {
    let print = PRINT_P.trim();
    let at = now();
    let ms = at.millis();
    // pinned for the role plan with no limit
    assert!(pins_text(&plan_line("plan", 0, "-"), "").pins(crate::Role::Plan, print, at));
    // the same key pinned for another role is not a plan key
    assert!(!pins_text(&plan_line("package", 0, "-"), "").pins(crate::Role::Plan, print, at));
    // another fingerprint is not pinned
    assert!(!pins_text(&plan_line("plan", 0, "-"), "").pins(crate::Role::Plan, "00", at));
    // outside the window (not yet valid, already over)
    let future = ms + 3_600_000;
    assert!(!pins_text(&plan_line("plan", future, "-"), "").pins(crate::Role::Plan, print, at));
    assert!(!pins_text(&plan_line("plan", 0, "1000"), "").pins(crate::Role::Plan, print, at));
    // revoked: the revoked list wins
    let revoked = format!("revoked {print}\n");
    assert!(!pins_text(&plan_line("plan", 0, "-"), &revoked).pins(crate::Role::Plan, print, at));
    // a clock behind the latest time the file has seen is not believed
    let seen = format!("latest-seen {}\n", ms + 3_600_000);
    assert!(!pins_text(&plan_line("plan", 0, "-"), &seen).pins(crate::Role::Plan, print, at));
}
