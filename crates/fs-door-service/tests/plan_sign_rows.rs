//! Rows of the plan signing word: human-only, one equal refusal, the rate bound, the audit line, the approval of what was shown, and the
//! signature over exactly the bytes.
//!
//! Pattern: Test rows over fake ports.

#![cfg(unix)]

use std::sync::Mutex;
use std::time::Duration;

use fs_connection_local::ConnectionFacts;
use fs_connection_local_contract::Acting;
use fs_core_os::PlanId;
use fs_core_value::{PartyKind, PersonRef, Reference};
use fs_door_client::{DoorClient, Verified};
use fs_door_service::{
    Approval, KeyUnavailable, PlanKey, PlanReader, PlanSigner, PlanView, SignAsk, SignAudit,
    SignReason, SignRefused,
};
use support::{Counter, RUN, Yes, ask, minter, peer, private_dir, run_ask, seat};

mod support;

const PLAN: &[u8] = b"format = \"fs-install-plan/2\"\npackage = \"tasks\"\n";

struct Reader;
impl PlanReader for Reader {
    fn view(&self, bytes: &[u8]) -> Option<PlanView> {
        bytes.starts_with(b"format").then(|| PlanView {
            steps: vec![fs_door_service::StepView::install(
                "rpm",
                "tasks",
                "1.2.3",
                &"00".repeat(32),
            )],
        })
    }
}

struct Says(bool, Mutex<Vec<PlanView>>);
impl Approval for Says {
    fn approves(&self, _: &Reference, _: &PlanId, view: &PlanView) -> bool {
        self.1.lock().unwrap().push(view.clone());
        self.0
    }
}

struct Key(bool, Mutex<Vec<Vec<u8>>>);
impl PlanKey for Key {
    fn sign(&self, bytes: &[u8]) -> Result<Vec<u8>, KeyUnavailable> {
        self.1.lock().unwrap().push(bytes.to_vec());
        if self.0 {
            Ok(vec![7; 8])
        } else {
            Err(KeyUnavailable)
        }
    }
}

#[derive(Default)]
struct Audit {
    signed: Mutex<Vec<(String, PlanView)>>,
    refused: Mutex<Vec<SignReason>>,
}
impl SignAudit for Audit {
    fn signed(&self, person: &Reference, _: &PlanId, view: &PlanView) {
        self.signed
            .lock()
            .unwrap()
            .push((person.canonical().clone(), view.clone()));
    }
    fn refused(&self, _: &Reference, reason: SignReason) {
        self.refused.lock().unwrap().push(reason);
    }
}

/// A call the door really verified: minted by the real minter, checked by the real client.
fn verified(
    make: impl FnOnce(&fs_door_service::Minter) -> fs_connection_local::Signed,
) -> Verified {
    let (counter, dir) = (Counter::at(200), private_dir());
    let minter = minter(&counter, &dir);
    let signed = make(&minter);
    let door = DoorClient::new(
        fs_door_service::DoorKey::load(dir.path()).unwrap().public(),
        "host-x",
        counter,
    );
    let facts = ConnectionFacts {
        connection: ask().connection,
        peer: peer(),
    };
    door.verify(&facts, Some(&signed)).unwrap()
}

fn person_call() -> Verified {
    verified(|m| m.mint(&ask(), &Yes).unwrap())
}

fn person() -> SignAsk {
    SignAsk::from_verified(&person_call(), true)
}

fn person_ref(text: &str) -> PersonRef {
    PersonRef {
        id: Reference::parse(text).unwrap(),
        kind: PartyKind::Person,
        frozen_copy: None,
    }
}

fn at(secs: u64) -> Duration {
    Duration::from_secs(secs)
}

#[test]
fn a_person_with_input_who_approves_gets_a_signature_over_exactly_the_bytes_and_one_audit_line() {
    let (says, key, audit) = (
        Says(true, Mutex::default()),
        Key(true, Mutex::default()),
        Audit::default(),
    );
    let signer = PlanSigner::new(&Reader, &says, &key, &audit, Duration::from_secs(60), 3);
    let done = signer.sign(&person(), PLAN, at(1)).unwrap();
    assert_eq!(done.id, PlanId::of_plan(PLAN));
    assert_eq!(*key.1.lock().unwrap(), vec![PLAN.to_vec()]);
    let line = audit.signed.lock().unwrap();
    assert_eq!(line.len(), 1);
    assert_eq!(line[0].0, "person:a");
    assert_eq!(says.1.lock().unwrap()[0].steps[0].package, "tasks");
}

#[test]
fn no_one_but_a_person_acting_alone_with_person_input_passes_and_the_refusal_is_one_equal_value() {
    let (says, key, audit) = (
        Says(true, Mutex::default()),
        Key(true, Mutex::default()),
        Audit::default(),
    );
    let signer = PlanSigner::new(&Reader, &says, &key, &audit, Duration::from_secs(60), 100);
    let ai = verified(|m| {
        let mut request = ask();
        request.caller = Reference::parse("urn:uuid:0192f5a0-7b1c-7cde-8f00-0000000000b2").unwrap();
        request.acting = Acting::Ai;
        request.seat = Some(seat("claude-reader"));
        request.principal = Some(person_ref("person:a"));
        m.mint(&request, &Yes).unwrap()
    });
    let run = verified(|m| {
        let parent = m.mint(&ask(), &Yes).unwrap();
        m.mint_run(&run_ask(RUN), &parent, &Yes).unwrap()
    });
    let delegated = verified(|m| {
        let mut request = ask();
        request.delegated = Some(Reference::parse("person:a").unwrap());
        m.mint(&request, &Yes).unwrap()
    });
    let cases = [
        SignAsk::from_verified(&ai, true),
        SignAsk::from_verified(&run, true),
        SignAsk::from_verified(&delegated, true),
        SignAsk::from_verified(&person_call(), false),
    ];
    for (n, ask) in cases.iter().enumerate() {
        assert_eq!(
            signer.sign(ask, PLAN, at(u64::try_from(n).unwrap())),
            Err(SignRefused)
        );
    }
    assert!(key.1.lock().unwrap().is_empty(), "nothing reached the key");
    assert!(
        says.1.lock().unwrap().is_empty(),
        "nothing was shown to the person"
    );
    assert_eq!(audit.refused.lock().unwrap().len(), cases.len());
    assert!(
        audit
            .refused
            .lock()
            .unwrap()
            .iter()
            .all(|r| *r == SignReason::NotHuman)
    );
}

#[test]
fn a_plan_that_does_not_read_or_is_not_approved_or_cannot_be_signed_is_refused_and_signs_nothing() {
    let audit = Audit::default();
    let (key, key_bad) = (Key(true, Mutex::default()), Key(false, Mutex::default()));
    let (yes, no) = (Says(true, Mutex::default()), Says(false, Mutex::default()));
    let win = Duration::from_secs(60);
    assert_eq!(
        PlanSigner::new(&Reader, &yes, &key, &audit, win, 9).sign(&person(), b"junk", at(1)),
        Err(SignRefused)
    );
    assert_eq!(
        PlanSigner::new(&Reader, &no, &key, &audit, win, 9).sign(&person(), PLAN, at(2)),
        Err(SignRefused)
    );
    assert_eq!(
        PlanSigner::new(&Reader, &yes, &key_bad, &audit, win, 9).sign(&person(), PLAN, at(3)),
        Err(SignRefused)
    );
    assert!(
        key.1.lock().unwrap().is_empty(),
        "no signature for an unread or unapproved plan"
    );
    assert_eq!(
        *audit.refused.lock().unwrap(),
        vec![
            SignReason::Unreadable,
            SignReason::NotApproved,
            SignReason::KeyFailed
        ]
    );
    assert!(audit.signed.lock().unwrap().is_empty());
}

#[test]
fn the_rate_bound_counts_every_request_and_the_window_slides() {
    let (says, key, audit) = (
        Says(true, Mutex::default()),
        Key(true, Mutex::default()),
        Audit::default(),
    );
    let signer = PlanSigner::new(&Reader, &says, &key, &audit, Duration::from_secs(60), 2);
    assert!(signer.sign(&person(), PLAN, at(1)).is_ok());
    assert!(signer.sign(&person(), PLAN, at(2)).is_ok());
    assert_eq!(signer.sign(&person(), PLAN, at(3)), Err(SignRefused));
    assert_eq!(*audit.refused.lock().unwrap(), vec![SignReason::RateBound]);
    assert!(
        signer.sign(&person(), PLAN, at(62)).is_ok(),
        "the first left the window"
    );
}

#[test]
fn bytes_over_the_plan_bound_are_refused_before_the_reader_or_the_key_see_them() {
    let (says, key, audit) = (
        Says(true, Mutex::default()),
        Key(true, Mutex::default()),
        Audit::default(),
    );
    let signer = PlanSigner::new(&Reader, &says, &key, &audit, Duration::from_secs(60), 9);
    let mut big = PLAN.to_vec();
    big.resize(
        usize::try_from(fs_door_signing::MAX_PLAN).unwrap() + 1,
        b'x',
    );
    assert_eq!(signer.sign(&person(), &big, at(1)), Err(SignRefused));
    assert_eq!(*audit.refused.lock().unwrap(), vec![SignReason::TooBig]);
    assert!(key.1.lock().unwrap().is_empty());
    assert!(says.1.lock().unwrap().is_empty());
    let mut exact = PLAN.to_vec();
    exact.resize(usize::try_from(fs_door_signing::MAX_PLAN).unwrap(), b'x');
    assert!(
        signer.sign(&person(), &exact, at(2)).is_ok(),
        "exactly the bound is allowed"
    );
}

#[test]
fn the_rate_bound_is_per_person() {
    let (says, key, audit) = (
        Says(true, Mutex::default()),
        Key(true, Mutex::default()),
        Audit::default(),
    );
    let signer = PlanSigner::new(&Reader, &says, &key, &audit, Duration::from_secs(60), 1);
    let other = verified(|m| {
        let mut request = ask();
        request.caller = Reference::parse("person:b").unwrap();
        m.mint(&request, &Yes).unwrap()
    });
    assert!(signer.sign(&person(), PLAN, at(1)).is_ok());
    assert_eq!(signer.sign(&person(), PLAN, at(2)), Err(SignRefused));
    assert!(
        signer
            .sign(&SignAsk::from_verified(&other, true), PLAN, at(3))
            .is_ok(),
        "another person has its own window"
    );
}
