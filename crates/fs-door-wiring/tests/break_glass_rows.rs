//! Rows of the break-glass reopen: it only turns stopped or unreadable into open, a leftover file never reopens a later stop, and a down
//! guard is reopened only for the last stop id the door recorded itself, once.
//!
//! Pattern: Test rows over fakes of the three ports (the file, the ledger, the audit). That a root-owned file under the system place is
//! read as `NamedStop` is proven on the installed layout (a test cannot make a root-owned file); here the fail-closed side of the real
//! file is proven.

#![cfg(unix)]

use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use fs_door_guard::{StopReading, StopScope, StopSource, StopState, StopUnreadable};
use fs_door_signing::FileFacts;
use fs_door_wiring::{BreakGlassAudit, BreakGlassStop, NamedStop, StopLedger, TrustedFileNamed};

const FACTS: FileFacts = FileFacts {
    owner: 0,
    mode: 0o600,
    device: 1,
    inode: 2,
    modified: 3,
};
const STOPPED: StopState = StopState::Stopped(StopScope::All);

/// A guard that answers what the test sets: a stop with an id, or unreadable.
struct Guard(Mutex<Result<(StopState, u64), ()>>);
impl Guard {
    fn set(&self, to: Result<(StopState, u64), ()>) {
        *self.0.lock().unwrap() = to;
    }
}
impl StopSource for &Guard {
    fn reading(&self) -> Result<StopReading, StopUnreadable> {
        match *self.0.lock().unwrap() {
            Ok((state, id)) => Ok(StopReading {
                state,
                age: Duration::ZERO,
                id,
            }),
            Err(()) => Err(StopUnreadable),
        }
    }
}

struct File(Option<u64>);
impl NamedStop for File {
    fn named(&self) -> Option<(u64, FileFacts)> {
        self.0.map(|id| (id, FACTS))
    }
}

struct Ledger {
    last: Option<u64>,
    used: Mutex<Option<u64>>,
    writable: AtomicBool,
}
impl Ledger {
    fn new(last: Option<u64>) -> Self {
        Self {
            last,
            used: Mutex::new(None),
            writable: AtomicBool::new(true),
        }
    }
}
impl StopLedger for &Ledger {
    fn last_stop(&self) -> Option<u64> {
        self.last
    }
    fn used_for(&self) -> Option<u64> {
        *self.used.lock().unwrap()
    }
    fn record_used(&self, id: u64) -> bool {
        if !self.writable.load(Ordering::SeqCst) {
            return false;
        }
        *self.used.lock().unwrap() = Some(id);
        true
    }
}

#[derive(Default)]
struct Audit {
    readable: Mutex<Vec<u64>>,
    unreadable: Mutex<Vec<u64>>,
}
impl BreakGlassAudit for &Audit {
    fn reopened(&self, id: u64, _: &Path, _: &FileFacts) {
        self.readable.lock().unwrap().push(id);
    }
    fn reopened_unreadable(&self, id: u64, _: &Path, _: &FileFacts) {
        self.unreadable.lock().unwrap().push(id);
    }
}

fn source<'a>(
    guard: &'a Guard,
    file: Option<u64>,
    ledger: &'a Ledger,
    audit: &'a Audit,
) -> BreakGlassStop<&'a Guard, File, &'a Ledger, &'a Audit> {
    BreakGlassStop::new(guard, File(file), ledger, audit, "/usr/share/x/break-glass")
}

fn state(source: &impl StopSource) -> Result<StopState, StopUnreadable> {
    source.reading().map(|reading| reading.state)
}

#[test]
fn a_file_naming_the_stop_that_is_pulled_reopens_it_once_in_the_audit_and_a_leftover_file_does_not()
{
    let (guard, ledger, audit) = (
        Guard(Mutex::new(Ok((STOPPED, 7)))),
        Ledger::new(Some(7)),
        Audit::default(),
    );
    let reopened = source(&guard, Some(7), &ledger, &audit);
    assert_eq!(state(&reopened), Ok(StopState::Open));
    assert_eq!(state(&reopened), Ok(StopState::Open));
    assert_eq!(
        *audit.readable.lock().unwrap(),
        [7],
        "one audit line per stop id"
    );
    // the same file, a later stop: still stopped
    guard.set(Ok((STOPPED, 8)));
    assert_eq!(state(&reopened), Ok(STOPPED));
    // no file, and a file for an older id: still stopped
    assert_eq!(state(&source(&guard, None, &ledger, &audit)), Ok(STOPPED));
    assert_eq!(
        state(&source(&guard, Some(7), &ledger, &audit)),
        Ok(STOPPED)
    );
}

#[test]
fn an_open_door_stays_open_and_open_is_never_turned_into_stopped() {
    let (guard, ledger, audit) = (
        Guard(Mutex::new(Ok((StopState::Open, 0)))),
        Ledger::new(Some(7)),
        Audit::default(),
    );
    assert_eq!(
        state(&source(&guard, Some(7), &ledger, &audit)),
        Ok(StopState::Open)
    );
    assert!(audit.readable.lock().unwrap().is_empty());
}

#[test]
fn a_down_guard_is_reopened_only_for_the_last_stop_the_door_recorded_and_only_once() {
    let (guard, ledger, audit) = (
        Guard(Mutex::new(Err(()))),
        Ledger::new(Some(7)),
        Audit::default(),
    );
    let reopened = source(&guard, Some(7), &ledger, &audit);
    assert_eq!(state(&reopened), Ok(StopState::Open));
    assert_eq!(
        *ledger.used.lock().unwrap(),
        Some(7),
        "recorded before it counts"
    );
    // the same episode goes on while the guard stays down; one audit line
    assert_eq!(state(&reopened), Ok(StopState::Open));
    assert_eq!(*audit.unreadable.lock().unwrap(), [7]);
    // after use, a fresh source (a restart: no memory of the episode) stays stopped
    let after_restart = source(&guard, Some(7), &ledger, &audit);
    assert_eq!(state(&after_restart), Err(StopUnreadable));
}

#[test]
fn a_down_guard_stays_stopped_for_an_older_id_without_a_record_or_when_the_ledger_cannot_write() {
    let guard = Guard(Mutex::new(Err(())));
    let audit = Audit::default();
    let ledger = Ledger::new(Some(7));
    assert_eq!(
        state(&source(&guard, Some(6), &ledger, &audit)),
        Err(StopUnreadable),
        "an older id"
    );
    assert_eq!(
        state(&source(&guard, Some(8), &ledger, &audit)),
        Err(StopUnreadable),
        "a newer id than recorded"
    );
    let none = Ledger::new(None);
    assert_eq!(
        state(&source(&guard, Some(7), &none, &audit)),
        Err(StopUnreadable),
        "no record"
    );
    let locked = Ledger::new(Some(7));
    locked.writable.store(false, Ordering::SeqCst);
    assert_eq!(
        state(&source(&guard, Some(7), &locked, &audit)),
        Err(StopUnreadable),
        "not written"
    );
    assert_eq!(
        state(&source(&guard, None, &ledger, &audit)),
        Err(StopUnreadable),
        "no file"
    );
    assert!(audit.unreadable.lock().unwrap().is_empty());
}

#[test]
fn when_the_guard_reads_again_its_reading_wins_at_once() {
    let (guard, ledger, audit) = (
        Guard(Mutex::new(Err(()))),
        Ledger::new(Some(7)),
        Audit::default(),
    );
    let reopened = source(&guard, Some(7), &ledger, &audit);
    assert_eq!(state(&reopened), Ok(StopState::Open));
    // the guard is back with a NEWER stop: stopped at once, the file names the old id
    guard.set(Ok((STOPPED, 8)));
    assert_eq!(state(&reopened), Ok(STOPPED));
    // and a down guard again does not reopen (the use was recorded)
    guard.set(Err(()));
    assert_eq!(state(&reopened), Err(StopUnreadable));
}

#[test]
fn the_real_file_names_nothing_outside_the_system_place_or_when_it_is_missing() {
    for file in [
        "/nonexistent/break-glass",
        "/tmp/break-glass",
        "relative/break-glass",
    ] {
        assert_eq!(TrustedFileNamed::new(file).named(), None, "{file}");
    }
}
