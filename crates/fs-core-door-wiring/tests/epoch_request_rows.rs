//! Rows of the epoch request: a stop is never delayed, a burst of revokes is folded and never lost, a raise that cannot be signed is owed
//! and retried first, and every request is audited.
//!
//! Pattern: Test rows (fake raiser, sink and audit).

#![cfg(unix)]

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use fs_core_door_client::SignedEpoch;
use fs_core_door_service::MintError;
use fs_core_door_wiring::{
    EpochAudit, EpochRaiser, EpochReason, EpochRequests, EpochSink, NotRaised, Pending,
    PendingStore, PendingUnreadable,
};

#[derive(Default)]
struct Raiser {
    raised: AtomicU64,
    fail: Mutex<bool>,
    explode: std::sync::atomic::AtomicBool,
}

impl EpochRaiser for Raiser {
    fn raise(&self) -> Result<SignedEpoch, MintError> {
        assert!(
            !self.explode.load(Ordering::SeqCst),
            "the door is killed inside the raise"
        );
        if *self.fail.lock().unwrap() {
            return Err(MintError::Unsignable);
        }
        let epoch = self.raised.fetch_add(1, Ordering::SeqCst) + 1;
        Ok(SignedEpoch {
            bytes: epoch.to_be_bytes().to_vec(),
            signature: [0; 64],
        })
    }
}

#[derive(Default)]
struct Sink(Mutex<Vec<u64>>);

impl EpochSink for Sink {
    fn announce(&self, event: &SignedEpoch) {
        self.0.lock().unwrap().push(u64::from_be_bytes(
            event.bytes.as_slice().try_into().unwrap(),
        ));
    }
}

#[derive(Default)]
struct Audit(Mutex<Vec<(EpochReason, Result<(), NotRaised>)>>, AtomicU64);

impl EpochAudit for Audit {
    fn asked(&self, reason: EpochReason, raised: Result<(), NotRaised>) {
        self.0.lock().unwrap().push((reason, raised));
    }
    fn store_failed(&self) {
        self.1.fetch_add(1, Ordering::SeqCst);
    }
}

const GAP: Duration = Duration::from_secs(10);

fn at(secs: u64) -> Duration {
    Duration::from_secs(secs)
}

#[test]
fn the_first_revoke_raises_at_once_and_is_announced_and_audited() {
    let (raiser, sink, audit) = (Raiser::default(), Sink::default(), Audit::default());
    let port = EpochRequests::new(&raiser, &sink, &audit, GAP);
    assert_eq!(port.request(EpochReason::Revoke, at(1)), Ok(()));
    assert_eq!(*sink.0.lock().unwrap(), vec![1]);
    assert_eq!(
        *audit.0.lock().unwrap(),
        vec![(EpochReason::Revoke, Ok(()))]
    );
}

#[test]
fn a_burst_of_revokes_is_folded_into_one_later_raise_and_none_is_answered_ok() {
    let (raiser, sink, audit) = (Raiser::default(), Sink::default(), Audit::default());
    let port = EpochRequests::new(&raiser, &sink, &audit, GAP);
    assert_eq!(port.request(EpochReason::Revoke, at(1)), Ok(()));
    for second in 2..6 {
        assert_eq!(
            port.request(EpochReason::Revoke, at(second)),
            Err(NotRaised::Folded)
        );
    }
    assert_eq!(raiser.raised.load(Ordering::SeqCst), 1);
    assert_eq!(port.due(at(5)), Ok(false), "the gap has not passed");
    assert_eq!(port.due(at(11)), Ok(true));
    assert_eq!(raiser.raised.load(Ordering::SeqCst), 2, "one raise for all");
    assert_eq!(port.due(at(30)), Ok(false), "nothing is waiting any more");
}

#[test]
fn a_stop_in_a_rate_limited_burst_raises_at_once_and_covers_the_folded_revokes() {
    let (raiser, sink, audit) = (Raiser::default(), Sink::default(), Audit::default());
    let port = EpochRequests::new(&raiser, &sink, &audit, GAP);
    assert_eq!(port.request(EpochReason::Revoke, at(1)), Ok(()));
    assert_eq!(
        port.request(EpochReason::Revoke, at(2)),
        Err(NotRaised::Folded)
    );
    assert_eq!(port.request(EpochReason::Stop, at(3)), Ok(()));
    assert_eq!(*sink.0.lock().unwrap(), vec![1, 2]);
    assert_eq!(
        port.due(at(30)),
        Ok(false),
        "the stop's raise covered the folded revoke"
    );
}

#[test]
fn a_raise_that_cannot_be_signed_is_owed_and_the_next_call_retries_it_first() {
    let (raiser, sink, audit) = (Raiser::default(), Sink::default(), Audit::default());
    let port = EpochRequests::new(&raiser, &sink, &audit, GAP);
    *raiser.fail.lock().unwrap() = true;
    assert_eq!(port.request(EpochReason::Stop, at(1)), Err(NotRaised::Owed));
    assert_eq!(
        port.request(EpochReason::Revoke, at(2)),
        Err(NotRaised::Owed),
        "an owed raise is never folded away"
    );
    *raiser.fail.lock().unwrap() = false;
    assert_eq!(port.due(at(3)), Ok(true), "an owed raise needs no gap");
    assert_eq!(*sink.0.lock().unwrap(), vec![1]);
}

/// A durable record that outlives the port: what a restart of the door finds.
struct Store {
    kept: Mutex<Option<Pending>>,
    writable: Mutex<bool>,
    readable: Mutex<bool>,
}

impl Store {
    fn new() -> Self {
        Self {
            kept: Mutex::new(None),
            writable: Mutex::new(true),
            readable: Mutex::new(true),
        }
    }
}

impl PendingStore for Store {
    fn read(&self) -> Result<Option<Pending>, PendingUnreadable> {
        if *self.readable.lock().unwrap() {
            Ok(*self.kept.lock().unwrap())
        } else {
            Err(PendingUnreadable)
        }
    }

    fn write(&self, pending: Pending) -> bool {
        if !*self.writable.lock().unwrap() {
            return false;
        }
        *self.kept.lock().unwrap() = Some(pending);
        true
    }
}

#[test]
fn an_owed_raise_survives_a_restart_and_the_new_port_makes_it_first() {
    let (raiser, sink, audit, store) = (
        Raiser::default(),
        Sink::default(),
        Audit::default(),
        Store::new(),
    );
    let before = EpochRequests::new(&raiser, &sink, &audit, GAP).with_store(&store);
    // the door is killed INSIDE the raise: after the intent was written and before the raiser answered
    raiser.explode.store(true, Ordering::SeqCst);
    let killed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = before.request(EpochReason::Stop, at(1));
    }));
    assert!(killed.is_err());
    assert_eq!(
        *store.kept.lock().unwrap(),
        Some(Pending {
            owed: true,
            folded: false
        }),
        "the intent stands on disk before the raiser is called"
    );
    raiser.explode.store(false, Ordering::SeqCst);
    let after = EpochRequests::new(&raiser, &sink, &audit, GAP).with_store(&store);
    assert_eq!(
        after.due(at(2)),
        Ok(true),
        "the owed raise is made without a request"
    );
    assert_eq!(*sink.0.lock().unwrap(), vec![1]);
    assert_eq!(*store.kept.lock().unwrap(), Some(Pending::default()));
}

#[test]
fn a_folded_revoke_survives_a_restart_and_is_raised_when_the_gap_has_passed() {
    let (raiser, sink, audit, store) = (
        Raiser::default(),
        Sink::default(),
        Audit::default(),
        Store::new(),
    );
    let before = EpochRequests::new(&raiser, &sink, &audit, GAP).with_store(&store);
    assert_eq!(before.request(EpochReason::Revoke, at(1)), Ok(()));
    assert_eq!(
        before.request(EpochReason::Revoke, at(2)),
        Err(NotRaised::Folded)
    );
    let after = EpochRequests::new(&raiser, &sink, &audit, GAP).with_store(&store);
    assert_eq!(
        after.due(at(3)),
        Ok(true),
        "a fresh port has no last raise: nothing holds it back"
    );
    assert_eq!(raiser.raised.load(Ordering::SeqCst), 2);
}

#[test]
fn a_store_that_cannot_be_read_starts_with_a_raise_owed_and_a_fold_that_cannot_be_written_raises_now()
 {
    let (raiser, sink, audit, store) = (
        Raiser::default(),
        Sink::default(),
        Audit::default(),
        Store::new(),
    );
    *store.readable.lock().unwrap() = false;
    let port = EpochRequests::new(&raiser, &sink, &audit, GAP).with_store(&store);
    assert_eq!(
        port.due(at(1)),
        Ok(true),
        "a lost record can never lose a revoke"
    );
    *store.readable.lock().unwrap() = true;
    *store.writable.lock().unwrap() = false;
    let (raiser2, sink2) = (Raiser::default(), Sink::default());
    let port2 = EpochRequests::new(&raiser2, &sink2, &audit, GAP).with_store(&store);
    assert_eq!(port2.request(EpochReason::Revoke, at(1)), Ok(()));
    assert_eq!(
        port2.request(EpochReason::Revoke, at(2)),
        Ok(()),
        "the fold could not be kept, so the revoke is raised now, which only tightens"
    );
    assert_eq!(raiser2.raised.load(Ordering::SeqCst), 2);
}

#[test]
fn an_owed_raise_that_cannot_be_written_down_is_its_own_outcome_and_is_audited() {
    let (raiser, sink, audit, store) = (
        Raiser::default(),
        Sink::default(),
        Audit::default(),
        Store::new(),
    );
    let port = EpochRequests::new(&raiser, &sink, &audit, GAP).with_store(&store);
    *store.writable.lock().unwrap() = false;
    *raiser.fail.lock().unwrap() = true;
    assert_eq!(
        port.request(EpochReason::Stop, at(1)),
        Err(NotRaised::Unrecorded)
    );
    assert_eq!(
        *audit.0.lock().unwrap(),
        vec![(EpochReason::Stop, Err(NotRaised::Unrecorded))]
    );
}

#[test]
fn a_store_whose_write_fails_still_raises_and_the_failure_is_audited() {
    let (raiser, sink, audit, store) = (
        Raiser::default(),
        Sink::default(),
        Audit::default(),
        Store::new(),
    );
    *store.writable.lock().unwrap() = false;
    let port = EpochRequests::new(&raiser, &sink, &audit, GAP).with_store(&store);
    assert_eq!(
        port.request(EpochReason::Stop, at(1)),
        Ok(()),
        "the raise is tried anyway"
    );
    assert_eq!(*sink.0.lock().unwrap(), vec![1]);
    assert!(
        audit.1.load(Ordering::SeqCst) >= 1,
        "the failure is never silent"
    );
}
