//! Rows of the seats of the door: a measured process gets the seat of its record and nothing else; every failure is no seat.

#![cfg(unix)]

use fs_connection_local_contract::Acting;
use fs_connection_local_contract::names::{HostName, ParticipantName};
use fs_core_os::PeerFacts;
use fs_core_os::ProcessStart;
use fs_core_os::UserId;
use fs_door_service::Seats;
use fs_door_wiring::{ImageId, PeerImages, SeatBook, SeatRecord};
use fs_door_wiring_kit::{FixedImage, InMemoryRecords};
use std::cell::Cell;
use std::rc::Rc;

use fs_core_value::{CheckedName as _, PartyKind, PersonRef, Reference};

fn peer() -> PeerFacts {
    PeerFacts {
        user: UserId::from_unix_uid(1000),
        pid: 42,
        started: ProcessStart::from_raw(5),
    }
}

fn image(path: &str) -> ImageId {
    ImageId {
        path: path.to_owned(),
        device: 1,
        inode: 77,
    }
}

fn reference(text: &str) -> Reference {
    Reference::parse(text).unwrap()
}

fn person(id: &str) -> PersonRef {
    PersonRef {
        id: reference(id),
        kind: PartyKind::Person,
        frozen_copy: None,
    }
}

fn record(path: &str, acting: Acting, principal: Option<PersonRef>) -> SeatRecord {
    SeatRecord {
        uid: 1000,
        image: image(path),
        caller: reference("person:a"),
        acting,
        seat: Some(ParticipantName::parse("seat-a").unwrap()),
        home: None,
        principal,
        audiences: vec![],
    }
}

fn book(
    records: InMemoryRecords,
    measured: Option<ImageId>,
) -> SeatBook<InMemoryRecords, FixedImage> {
    SeatBook::new(records, FixedImage(measured))
}

fn with(record: SeatRecord, input: bool) -> InMemoryRecords {
    InMemoryRecords {
        input_images: if input {
            vec![record.image.clone()]
        } else {
            vec![]
        },
        records: vec![record],
        broken: false,
    }
}

/// The connection of a measured peer to the door socket.
fn facts(peer: PeerFacts) -> fs_connection_local::ConnectionFacts {
    fs_connection_local::ConnectionFacts {
        connection: fs_connection_local_contract::ConnectionId::from_bytes([9; 16]),
        peer,
    }
}

#[test]
fn a_program_with_a_record_gets_exactly_the_seat_of_that_record() {
    let rec = record("/usr/bin/compositor", Acting::Person, None);
    let seated = book(with(rec.clone(), true), Some(rec.image.clone()))
        .seat_of(&facts(peer()))
        .unwrap();
    assert_eq!(seated.caller, rec.caller);
    assert_eq!(seated.acting, Acting::Person);
    assert_eq!(seated.seat, rec.seat);
    assert!(seated.principal.is_none());
}

#[test]
fn a_program_without_a_record_or_with_an_unmeasured_image_or_another_image_gets_no_seat() {
    let rec = record("/usr/bin/compositor", Acting::Person, None);
    assert!(
        book(with(rec.clone(), true), Some(image("/usr/bin/other")))
            .seat_of(&facts(peer()))
            .is_none()
    );
    assert!(
        book(with(rec, true), None)
            .seat_of(&facts(peer()))
            .is_none(),
        "an image that could not be measured"
    );
}

#[test]
fn another_user_with_the_same_image_gets_no_seat() {
    let rec = record("/usr/bin/compositor", Acting::Person, None);
    let other = PeerFacts {
        user: UserId::from_unix_uid(1001),
        ..peer()
    };
    assert!(
        book(with(rec.clone(), true), Some(rec.image))
            .seat_of(&facts(other))
            .is_none()
    );
}

#[test]
fn an_unreadable_record_store_gives_no_seat() {
    let rec = record("/usr/bin/compositor", Acting::Person, None);
    let mut records = with(rec.clone(), true);
    records.broken = true;
    assert!(
        book(records, Some(rec.image))
            .seat_of(&facts(peer()))
            .is_none()
    );
}

#[test]
fn a_person_seat_for_a_program_that_takes_no_person_input_gets_no_seat() {
    let rec = record("/usr/bin/some-tool", Acting::Person, None);
    assert!(
        book(with(rec.clone(), false), Some(rec.image))
            .seat_of(&facts(peer()))
            .is_none()
    );
}

#[test]
fn a_machine_seat_of_the_same_program_is_fine_when_it_names_a_person() {
    let rec = record(
        "/usr/bin/some-tool",
        Acting::Machine,
        Some(person("person:b")),
    );
    let seated = book(with(rec.clone(), false), Some(rec.image))
        .seat_of(&facts(peer()))
        .unwrap();
    assert_eq!(seated.acting, Acting::Machine);
    assert_eq!(seated.principal.unwrap().id, reference("person:b"));
}

#[test]
fn the_records_that_break_the_principal_rules_give_no_seat() {
    let broken = [
        // a machine or an AI without a person as principal
        record("/usr/bin/x", Acting::Machine, None),
        record("/usr/bin/x", Acting::Ai, None),
        // a principal that is not a person
        record(
            "/usr/bin/x",
            Acting::Ai,
            Some(PersonRef {
                kind: PartyKind::Group,
                ..person("person:b")
            }),
        ),
        // a person that names another principal
        record("/usr/bin/x", Acting::Person, Some(person("person:b"))),
        // a run is never a seat: runs are stamped from a parent
        record("/usr/bin/x", Acting::Run, Some(person("person:b"))),
    ];
    for rec in broken {
        assert!(
            book(with(rec.clone(), true), Some(rec.image))
                .seat_of(&facts(peer()))
                .is_none(),
            "{:?}",
            rec.acting
        );
    }
}

/// A careless store: it hands out its one record whoever asks. The book must not believe it.
struct Careless(SeatRecord);

impl fs_door_wiring::SeatRecords for Careless {
    fn record_of(
        &self,
        _user: &UserId,
        _image: &ImageId,
    ) -> Result<Option<SeatRecord>, fs_door_wiring::RecordsError> {
        Ok(Some(self.0.clone()))
    }

    fn takes_person_input(&self, _image: &ImageId) -> Result<bool, fs_door_wiring::RecordsError> {
        Ok(true)
    }
}

#[test]
fn a_record_of_another_user_or_another_image_is_not_believed_even_when_the_store_hands_it_out() {
    let rec = record("/usr/bin/compositor", Acting::Person, None);
    let other_user = PeerFacts {
        user: UserId::from_unix_uid(1001),
        ..peer()
    };
    let same = SeatBook::new(Careless(rec.clone()), FixedImage(Some(rec.image.clone())));
    assert!(same.seat_of(&facts(peer())).is_some());
    assert!(same.seat_of(&facts(other_user)).is_none());
    let other_image = SeatBook::new(Careless(rec), FixedImage(Some(image("/usr/bin/other"))));
    assert!(other_image.seat_of(&facts(peer())).is_none());
}

#[test]
fn an_updated_program_with_the_same_path_and_a_new_inode_keeps_its_seat_and_another_path_does_not()
{
    let rec = record("/usr/bin/compositor", Acting::Person, None);
    let updated = ImageId {
        inode: 99,
        ..rec.image.clone()
    };
    assert!(
        book(with(rec.clone(), true), Some(updated))
            .seat_of(&facts(peer()))
            .is_some()
    );
    let moved = ImageId {
        path: "/usr/bin/copy".to_owned(),
        ..rec.image.clone()
    };
    assert!(
        book(with(rec, true), Some(moved))
            .seat_of(&facts(peer()))
            .is_none()
    );
}

/// Measures the peer and counts the looks; every look can give another image (a program that was swapped between two looks).
struct Counting {
    looks: Rc<Cell<u32>>,
    images: Vec<ImageId>,
}

impl PeerImages for Counting {
    fn image_of(&self, _peer: &PeerFacts) -> Option<ImageId> {
        let at = self.looks.get() as usize;
        self.looks.set(self.looks.get() + 1);
        self.images.get(at).or(self.images.last()).cloned()
    }
}

#[test]
fn the_seat_carries_the_audiences_of_its_own_record_and_the_peer_is_measured_exactly_once() {
    let mut rec = record("/usr/bin/compositor", Acting::Person, None);
    rec.audiences = vec![HostName::parse("host-x").unwrap()];
    // A second look would find another program (a swap between the seat and the decision): the book looks once, so the audiences are
    // the ones of the record of the FIRST look, and a second look is never asked for.
    let looks = Rc::new(Cell::new(0));
    let counting = Counting {
        looks: Rc::clone(&looks),
        images: vec![rec.image.clone(), image("/usr/bin/other")],
    };
    let book = SeatBook::new(with(rec.clone(), true), counting);
    let seated = book.seat_of(&facts(peer())).unwrap();
    assert_eq!(seated.audiences, rec.audiences);
    assert_eq!(
        looks.get(),
        1,
        "the peer is measured exactly once per seat lookup"
    );
}
