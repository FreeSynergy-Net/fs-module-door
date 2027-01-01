//! Rows of the epoch that follows the seat records: a change raises it and is announced; the same file does not; a refused file closes
//! the door and also raises it; a raiser that fails changes nothing.
//!
//! Pattern: Test rows (fake raiser and sink, a real file on the person's floor, the folder below the target folder of the build).

#![cfg(unix)]

use fs_core_os::UserId;
use std::fs;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use fs_core_os::PathFloor;
use fs_core_value::CheckedName as _;
use fs_door_client::SignedEpoch;
use fs_door_service::MintError;

use fs_door_wiring::{EpochRaiser, EpochSink, ImageId, RecordWatch, Reloaded, SeatRecords as _};

const PERSON: &str = "urn:uuid:00000000-0000-4000-8000-000000000001";
const AI: &str = "urn:uuid:00000000-0000-4000-8000-000000000002";

#[derive(Default)]
struct Raiser {
    raised: AtomicU64,
    fail: Mutex<bool>,
}

impl EpochRaiser for Raiser {
    fn raise(&self) -> Result<SignedEpoch, MintError> {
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
struct Sink {
    heard: Mutex<Vec<u64>>,
}

impl EpochSink for Sink {
    fn announce(&self, event: &SignedEpoch) {
        self.heard.lock().unwrap().push(u64::from_be_bytes(
            event.bytes.as_slice().try_into().unwrap(),
        ));
    }
}

fn image() -> ImageId {
    ImageId {
        path: "/usr/bin/fs-agent".to_owned(),
        device: 1,
        inode: 1,
    }
}

fn row(seat: &str) -> String {
    format!(
        "format = \"fs-seat-records/1\"\n\n[[record]]\nacting = \"ai\"\nuid = 1000\nimage = \"/usr/bin/fs-agent\"\ncaller = \"{AI}\"\nseat = \"{seat}\"\nprincipal = \"{PERSON}\"\n"
    )
}

fn folder() -> tempfile::TempDir {
    tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap()
}

#[test]
fn a_changed_file_puts_the_new_records_in_force_and_raises_and_announces_the_epoch() {
    let (dir, raiser, sink) = (folder(), Raiser::default(), Sink::default());
    let path = dir.path().join("records");
    fs::write(&path, row("seat-one")).unwrap();
    let watch = RecordWatch::open(&path, PathFloor::Person, &raiser, &sink);
    assert!(
        watch
            .record_of(&UserId::from_unix_uid(1000), &image())
            .unwrap()
            .is_some()
    );
    assert_eq!(watch.reload().unwrap(), Reloaded::Same);
    assert_eq!(
        raiser.raised.load(Ordering::SeqCst),
        0,
        "the same file raises nothing"
    );
    fs::write(&path, row("seat-two")).unwrap();
    assert_eq!(watch.reload().unwrap(), Reloaded::Changed);
    assert_eq!(*sink.heard.lock().unwrap(), vec![1]);
    let seat = watch
        .record_of(&UserId::from_unix_uid(1000), &image())
        .unwrap()
        .unwrap()
        .seat;
    assert_eq!(seat.unwrap().as_str(), "seat-two");
}

#[test]
fn a_seat_taken_out_of_the_file_leaves_no_record_and_raises_the_epoch() {
    let (dir, raiser, sink) = (folder(), Raiser::default(), Sink::default());
    let path = dir.path().join("records");
    fs::write(&path, row("seat-one")).unwrap();
    let watch = RecordWatch::open(&path, PathFloor::Person, &raiser, &sink);
    fs::write(&path, "format = \"fs-seat-records/1\"\n").unwrap();
    assert_eq!(watch.reload().unwrap(), Reloaded::Changed);
    assert!(
        watch
            .record_of(&UserId::from_unix_uid(1000), &image())
            .unwrap()
            .is_none()
    );
    assert_eq!(raiser.raised.load(Ordering::SeqCst), 1);
}

#[test]
fn a_refused_file_closes_the_door_instead_of_keeping_the_old_records() {
    let (dir, raiser, sink) = (folder(), Raiser::default(), Sink::default());
    let path = dir.path().join("records");
    fs::write(&path, row("seat-one")).unwrap();
    let watch = RecordWatch::open(&path, PathFloor::Person, &raiser, &sink);
    fs::write(&path, "record garbage\n").unwrap();
    assert_eq!(watch.reload().unwrap(), Reloaded::Closed);
    assert!(
        watch
            .record_of(&UserId::from_unix_uid(1000), &image())
            .unwrap()
            .is_none()
    );
    assert_eq!(*sink.heard.lock().unwrap(), vec![1]);
    // the file is mended: the records come back and the epoch rises again
    fs::write(&path, row("seat-one")).unwrap();
    assert_eq!(watch.reload().unwrap(), Reloaded::Changed);
    assert!(
        watch
            .record_of(&UserId::from_unix_uid(1000), &image())
            .unwrap()
            .is_some()
    );
    assert_eq!(*sink.heard.lock().unwrap(), vec![1, 2]);
}

#[test]
fn a_file_that_is_refused_at_the_start_is_an_empty_book() {
    let (dir, raiser, sink) = (folder(), Raiser::default(), Sink::default());
    let watch = RecordWatch::open(
        &dir.path().join("missing"),
        PathFloor::Person,
        &raiser,
        &sink,
    );
    assert!(
        watch
            .record_of(&UserId::from_unix_uid(1000), &image())
            .unwrap()
            .is_none()
    );
}

#[test]
fn a_raiser_that_fails_closes_the_door_and_the_raise_is_retried_by_the_next_reload() {
    let (dir, raiser, sink) = (folder(), Raiser::default(), Sink::default());
    let path = dir.path().join("records");
    fs::write(&path, row("seat-one")).unwrap();
    let watch = RecordWatch::open(&path, PathFloor::Person, &raiser, &sink);
    *raiser.fail.lock().unwrap() = true;
    fs::write(&path, "format = \"fs-seat-records/1\"\n").unwrap();
    assert!(watch.reload().is_err());
    assert!(sink.heard.lock().unwrap().is_empty());
    assert!(
        watch
            .record_of(&UserId::from_unix_uid(1000), &image())
            .unwrap()
            .is_none(),
        "a seat that was taken away keeps nothing because an event could not be signed"
    );
    // still failing: the raise stays owed and the door stays closed
    assert!(watch.reload().is_err());
    *raiser.fail.lock().unwrap() = false;
    // the retry raises once and puts the file read now in force under that one event
    assert_eq!(watch.reload().unwrap(), Reloaded::Changed);
    assert_eq!(watch.reload().unwrap(), Reloaded::Same);
    assert_eq!(*sink.heard.lock().unwrap(), vec![1]);
}

#[test]
fn a_file_that_stays_refused_raises_the_epoch_once() {
    let (dir, raiser, sink) = (folder(), Raiser::default(), Sink::default());
    let path = dir.path().join("records");
    fs::write(&path, row("seat-one")).unwrap();
    let watch = RecordWatch::open(&path, PathFloor::Person, &raiser, &sink);
    fs::write(&path, "record garbage\n").unwrap();
    assert_eq!(watch.reload().unwrap(), Reloaded::Closed);
    assert_eq!(watch.reload().unwrap(), Reloaded::Same);
    assert_eq!(watch.reload().unwrap(), Reloaded::Same);
    assert_eq!(*sink.heard.lock().unwrap(), vec![1]);
}

#[test]
fn a_refused_file_with_a_failing_raiser_leaves_the_door_closed() {
    let (dir, raiser, sink) = (folder(), Raiser::default(), Sink::default());
    let path = dir.path().join("records");
    fs::write(&path, row("seat-one")).unwrap();
    let watch = RecordWatch::open(&path, PathFloor::Person, &raiser, &sink);
    *raiser.fail.lock().unwrap() = true;
    fs::write(&path, "record garbage\n").unwrap();
    assert!(watch.reload().is_err());
    assert!(
        watch
            .record_of(&UserId::from_unix_uid(1000), &image())
            .unwrap()
            .is_none(),
        "no seat is served while the epoch could not be raised"
    );
    assert!(sink.heard.lock().unwrap().is_empty());
}
