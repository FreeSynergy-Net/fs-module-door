//! Rows of the AI seat sessions of the door socket (`SessionSeats`): a session belongs to the connection that logged in, the stamp it
//! gets names the ACTOR of the seat as caller and the voucher as principal, and every failure is `None`/`false`.

#![cfg(unix)]

use fs_core_os::ProcessStart;
use fs_core_os::UserId;
use std::cell::Cell;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use fs_connection_local::ConnectionFacts;
use fs_connection_local_contract::names::{HostName, ParticipantName};
use fs_connection_local_contract::{Acting, ConnectionId};
use fs_core_os::PeerFacts;
use fs_core_time::{BootId, Ticks, TicksSource, Utc};
use fs_core_value::{CheckedName as _, CommandWord, ModuleName, PartyKind, PersonRef, Reference};
use fs_door_guard::{Capability, StopGuard, StopReading, StopSource, StopState, StopUnreadable};
use fs_door_service::Seats;
use fs_door_session::{
    AiSeat, AiSeats, Consent, Consents, ConsentsFailure, EpochStore, Epochs, Lifetime, Parts,
    SeatsFailure, StoreFailure, Switches, SwitchesFailure, WallClock,
};
use fs_door_wiring::{ImageId, SessionSeats};
use fs_door_wiring_kit::FixedImage;

const NOW: i64 = 1_000;
const END: i64 = 9_000_000;

fn reference(n: u8) -> Reference {
    Reference::parse(&format!(
        "urn:uuid:00000000-0000-4000-8000-0000000000{n:02}"
    ))
    .unwrap()
}

fn person(n: u8) -> PersonRef {
    PersonRef {
        id: reference(n),
        kind: PartyKind::Person,
        frozen_copy: None,
    }
}

fn seat_name() -> ParticipantName {
    ParticipantName::from_spelling("claude-reader").unwrap()
}

struct Seat(Cell<u8>);

impl AiSeats for Seat {
    fn seat(&self, user: &UserId, name: &ParticipantName) -> Result<Option<AiSeat>, SeatsFailure> {
        Ok(
            (*user == UserId::from_unix_uid(1000) && *name == seat_name()).then(|| AiSeat {
                name: seat_name(),
                uid: 1000,
                image_path: "/usr/bin/fs-mcp".to_owned(),
                actor: reference(self.0.get()),
                voucher: person(1),
                words: vec!["files.list".to_owned()],
            }),
        )
    }

    fn vouched_by(&self, _voucher: &PersonRef) -> Result<Vec<ParticipantName>, SeatsFailure> {
        Ok(vec![seat_name()])
    }
}

struct Consenting;

impl Consents for Consenting {
    fn consent(&self, seat: &ParticipantName) -> Result<Option<Consent>, ConsentsFailure> {
        Ok(Some(Consent {
            seat: seat.clone(),
            owner: person(1),
            until: Utc::from_millis(END),
        }))
    }
}

struct Wall;

impl WallClock for Wall {
    fn now(&self) -> Option<Utc> {
        Some(Utc::from_millis(NOW))
    }
}

struct Epoch0;

impl EpochStore for Epoch0 {
    fn read(&self, _seat: &ParticipantName) -> Result<u64, StoreFailure> {
        Ok(0)
    }
    fn write(&self, _seat: &ParticipantName, _epoch: u64) -> Result<(), StoreFailure> {
        Ok(())
    }
}

struct Open;

impl Switches for Open {
    fn mcp_enabled(&self) -> Result<bool, SwitchesFailure> {
        Ok(true)
    }
}

struct Boot;

impl TicksSource for Boot {
    fn read(&self) -> Option<(BootId, Ticks)> {
        Some((
            BootId::parse("boot-1").unwrap(),
            Ticks::since_boot(Duration::from_secs(100)),
        ))
    }
}

struct NotStopped(Arc<Mutex<()>>);

impl StopSource for NotStopped {
    fn reading(&self) -> Result<StopReading, StopUnreadable> {
        let _ = &self.0;
        Ok(StopReading {
            state: StopState::Open,
            age: Duration::ZERO,
            id: 0,
        })
    }
}

fn peer() -> PeerFacts {
    PeerFacts {
        user: UserId::from_unix_uid(1000),
        pid: 4242,
        started: ProcessStart::from_raw(50),
    }
}

fn facts(n: u8) -> ConnectionFacts {
    ConnectionFacts {
        connection: ConnectionId::from_bytes([n; 16]),
        peer: peer(),
    }
}

/// The ports of one door; the seat's actor is `actor`.
struct Door {
    seats: Seat,
    epochs_store: Epoch0,
    stop: StopGuard,
}

fn door(actor: u8) -> Door {
    Door {
        seats: Seat(Cell::new(actor)),
        epochs_store: Epoch0,
        stop: StopGuard::new(
            Box::new(NotStopped(Arc::new(Mutex::new(())))),
            Capability::new(
                ModuleName::parse("fs-module-guard").unwrap(),
                CommandWord::parse("reopen").unwrap(),
            ),
            Duration::from_secs(3),
        ),
    }
}

fn image(path: &str) -> FixedImage {
    FixedImage(Some(ImageId {
        path: path.to_owned(),
        device: 1,
        inode: 1,
    }))
}

fn with_sessions<R>(
    door: &Door,
    images: FixedImage,
    run: impl FnOnce(&SessionSeats<'_, FixedImage>) -> R,
) -> R {
    let epochs = Epochs::new(&door.epochs_store);
    let parts = Parts {
        seats: &door.seats,
        consents: &Consenting,
        wall: &Wall,
        epochs: &epochs,
        switches: &Open,
        stop: &door.stop,
        clock: &Boot,
        lifetime: Lifetime::default_hour(),
    };
    let sessions = SessionSeats::new(parts, images, vec![HostName::parse("host-x").unwrap()]);
    run(&sessions)
}

#[test]
fn without_a_login_the_connection_has_no_seat() {
    with_sessions(&door(0xa1), image("/usr/bin/fs-mcp"), |s| {
        assert!(s.seat_of(&facts(1)).is_none());
    });
}

#[test]
fn a_session_stamps_as_the_actor_of_the_seat_with_the_voucher_as_principal_and_its_words() {
    with_sessions(&door(0xa1), image("/usr/bin/fs-mcp"), |s| {
        assert!(s.login(&facts(1), &seat_name()));
        let seated = s.seat_of(&facts(1)).unwrap();
        assert_eq!(seated.caller, reference(0xa1));
        assert_ne!(seated.caller, person(1).id);
        assert_eq!(seated.acting, Acting::Ai);
        assert_eq!(seated.seat, Some(seat_name()));
        assert_eq!(seated.principal, Some(person(1)));
        assert_eq!(seated.words, Some(vec!["files.list".to_owned()]));
    });
}

#[test]
fn the_session_belongs_to_its_connection_and_ends_with_it() {
    with_sessions(&door(0xa1), image("/usr/bin/fs-mcp"), |s| {
        assert!(s.login(&facts(1), &seat_name()));
        assert!(
            s.seat_of(&facts(2)).is_none(),
            "another connection has no session"
        );
        s.end(&facts(1).connection);
        assert!(s.seat_of(&facts(1)).is_none());
    });
}

#[test]
fn a_login_of_a_program_that_is_not_the_seats_or_of_an_unknown_seat_opens_nothing() {
    with_sessions(&door(0xa1), image("/usr/bin/other"), |s| {
        assert!(!s.login(&facts(1), &seat_name()));
        assert!(s.seat_of(&facts(1)).is_none());
    });
    with_sessions(&door(0xa1), FixedImage(None), |s| {
        assert!(!s.login(&facts(1), &seat_name()));
    });
    with_sessions(&door(0xa1), image("/usr/bin/fs-mcp"), |s| {
        let other = ParticipantName::from_spelling("claude-other").unwrap();
        assert!(!s.login(&facts(1), &other));
    });
}

#[test]
fn a_changed_actor_in_the_seat_record_ends_the_open_session() {
    let door = door(0xa1);
    with_sessions(&door, image("/usr/bin/fs-mcp"), |s| {
        assert!(s.login(&facts(1), &seat_name()));
        door.seats.0.set(0xa2);
        assert!(s.seat_of(&facts(1)).is_none());
    });
}
