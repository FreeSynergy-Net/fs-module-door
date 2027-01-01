//! Rows of the seat session on the door socket: a login names a seat and nothing else, a session belongs to ITS connection, a stamp
//! ask names a command word that the session's words must hold (refused before anything is signed), and the session ends with the
//! connection.

#![cfg(all(unix, fs_os_fake))]

mod support;

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use fs_connection_local::{
    Answer, Audit, CallError, Client, ConnectionFacts, Handler, Message, Signed, accept_with_node,
};
use fs_connection_local_contract::names::{HostName, ParticipantName};
use fs_connection_local_contract::{Acting, ConnectionId, StampedWord};
use fs_core_os::PeerFacts;
use fs_core_os::fake::{FakeNode, link_pair};
use fs_core_os::{AwayReason, Refusal};
use fs_core_value::{CheckedName, PartyKind, PersonRef, Reference};
use fs_door_client::{Ask, DoorClient, SeatLink, Verified, serve_host};
use fs_door_service::{DoorKey, Minter, Seated, Seats, serve_door};
use support::{Counter, Yes, peer, private_dir};

/// Door sessions as a fake keeps them: a login of the one known seat opens a session on the connection that said it.
#[derive(Default)]
struct Sessions {
    open: Mutex<HashSet<[u8; 16]>>,
    ended: Mutex<Vec<[u8; 16]>>,
}

fn seat_name() -> ParticipantName {
    ParticipantName::parse("claude-reader").unwrap()
}

impl Seats for Sessions {
    fn seat_of(&self, connection: &ConnectionFacts) -> Option<Seated> {
        self.open
            .lock()
            .unwrap()
            .contains(connection.connection.as_bytes())
            .then(|| Seated {
                caller: Reference::parse("urn:uuid:0192f5a0-7b1c-7cde-8f00-0000000000a1").unwrap(),
                acting: Acting::Ai,
                seat: Some(seat_name()),
                home: None,
                audiences: vec![HostName::parse("host-x").unwrap()],
                principal: Some(PersonRef {
                    id: Reference::parse("person:a").unwrap(),
                    kind: PartyKind::Person,
                    frozen_copy: None,
                }),
                words: Some(vec!["files/list".to_owned()]),
            })
    }

    fn login(&self, connection: &ConnectionFacts, seat: &ParticipantName) -> bool {
        let known = *seat == seat_name();
        if known {
            self.open
                .lock()
                .unwrap()
                .insert(*connection.connection.as_bytes());
        }
        known
    }

    fn end(&self, connection: &ConnectionId) {
        self.open.lock().unwrap().remove(connection.as_bytes());
        self.ended.lock().unwrap().push(*connection.as_bytes());
    }
}

/// An audit that keeps nothing (these rows read the answers).
struct Silent;

impl Audit for Silent {
    fn refused(&self, _facts: &ConnectionFacts, _reason: &dyn std::fmt::Debug) {}
    fn declined(&self, _facts: &ConnectionFacts, _code: &str) {}
    fn dropped(&self, _facts: &ConnectionFacts, _why: &fs_connection_local::frame::FrameError) {}
}

struct Echo;

impl Handler<Verified> for Echo {
    fn handle(&self, call: &Verified, _body: &[u8]) -> Answer {
        Answer::Body(
            call.stamp()
                .seat()
                .map_or(Vec::new(), |s| s.as_str().as_bytes().to_vec()),
        )
    }
}

struct Rig {
    door: Client<fs_core_os::Link>,
    host: Client<fs_core_os::Link>,
    sessions: Arc<Sessions>,
    _dir: tempfile::TempDir,
}

fn node(peer: PeerFacts) -> FakeNode {
    FakeNode::new(
        Ok(peer.clone()),
        Err(Refusal::Away(AwayReason::NotAnswered)),
    )
    .with_me(peer.user.clone())
}

fn rig() -> Rig {
    let sessions = Arc::new(Sessions::default());
    let (door, host, dir) = rig_for(sessions.clone());
    Rig {
        door,
        host,
        sessions,
        _dir: dir,
    }
}

type Wire = Client<fs_core_os::Link>;

fn rig_for<S: Seats + Send + Sync + 'static>(seats: Arc<S>) -> (Wire, Wire, tempfile::TempDir) {
    let (counter, dir) = (Counter::at(200), private_dir());
    let key = DoorKey::create(dir.path()).unwrap();
    let public = key.public();
    let minter = Minter::new(key, counter.clone(), std::time::Duration::from_secs(300), 3).unwrap();
    let (door_end, caller_end) = link_pair().unwrap();
    let accepted = accept_with_node(&node(peer()), &door_end).unwrap();
    let served = seats;
    std::thread::spawn(move || {
        let mut stream = door_end;
        let _ = serve_door(&mut stream, &accepted, &minter, &*served, &Yes, &Silent);
    });
    let (host_end, host_caller) = link_pair().unwrap();
    let host_accepted = accept_with_node(&node(peer()), &host_end).unwrap();
    std::thread::spawn(move || {
        let mut stream = host_end;
        let client = DoorClient::new(public, "host-x", counter);
        let _ = serve_host(&mut stream, &host_accepted, &client, &Echo, &Silent);
    });
    (
        Client::connect(caller_end).unwrap(),
        Client::connect(host_caller).unwrap(),
        dir,
    )
}

fn ask(connection: ConnectionId, word: Option<&str>) -> Ask {
    Ask {
        audience: HostName::parse("host-x").unwrap(),
        connection,
        delegated: None,
        run: None,
        word: word.map(|w| StampedWord::parse(w).unwrap()),
    }
}

fn stamp(rig: &mut Rig, word: Option<&str>) -> Result<Signed, CallError> {
    let body = ask(rig.host.connection(), word).to_bytes().unwrap();
    rig.door
        .call(None, body)
        .map(|answer| Message::from_bytes(&answer).unwrap().stamp.unwrap())
}

#[test]
fn without_a_login_there_is_no_stamp() {
    let mut rig = rig();
    assert!(matches!(
        stamp(&mut rig, Some("files/list")),
        Err(CallError::Refused)
    ));
}

#[test]
fn a_login_of_an_unknown_seat_opens_nothing() {
    let rig = rig();
    let other = ParticipantName::parse("claude-other").unwrap();
    assert!(SeatLink::open(rig.door, &other).is_err());
    assert!(rig.sessions.open.lock().unwrap().is_empty());
}

#[test]
fn a_session_stamps_for_a_word_of_its_profile_and_the_host_sees_an_ai_seat() {
    let rig = rig();
    let host_connection = rig.host.connection();
    let mut host = rig.host;
    let mut link = SeatLink::open(rig.door, &seat_name()).unwrap();
    let signed = link
        .stamp(&ask(host_connection, Some("files/list")))
        .unwrap();
    assert_eq!(
        host.call(Some(signed), Vec::new()).unwrap(),
        b"claude-reader"
    );
}

#[test]
fn the_stamp_of_a_session_is_bound_to_the_module_and_the_word_it_was_asked_for() {
    let rig = rig();
    let host_connection = rig.host.connection();
    let mut link = SeatLink::open(rig.door, &seat_name()).unwrap();
    let signed = link
        .stamp(&ask(host_connection, Some("files/list")))
        .unwrap();
    let stamp = fs_connection_local_contract::canonical::decode(&signed.bytes).unwrap();
    assert_eq!(
        stamp.word().map(StampedWord::canonical).as_deref(),
        Some("files/list")
    );
}

#[test]
fn a_word_outside_the_profile_or_no_word_is_refused_before_a_stamp_is_made() {
    let rig = rig();
    let host_connection = rig.host.connection();
    let mut link = SeatLink::open(rig.door, &seat_name()).unwrap();
    for word in [Some("files/delete"), None] {
        assert!(link.stamp(&ask(host_connection, word)).is_err());
    }
}

#[test]
fn dropping_the_link_ends_the_session() {
    let rig = rig();
    let sessions = rig.sessions.clone();
    let link = SeatLink::open(rig.door, &seat_name()).unwrap();
    assert_eq!(sessions.open.lock().unwrap().len(), 1);
    drop(link);
    for _ in 0..200 {
        if sessions.open.lock().unwrap().is_empty() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the session outlived its connection");
}

/// A door whose seat is an AI that nobody limited (no word list), or a machine with none.
struct Unlimited(Acting);

impl Seats for Unlimited {
    fn seat_of(&self, _connection: &ConnectionFacts) -> Option<Seated> {
        Some(Seated {
            caller: Reference::parse("urn:uuid:0192f5a0-7b1c-7cde-8f00-0000000000a1").unwrap(),
            acting: self.0,
            seat: Some(seat_name()),
            home: None,
            audiences: vec![HostName::parse("host-x").unwrap()],
            principal: Some(PersonRef {
                id: Reference::parse("person:a").unwrap(),
                kind: PartyKind::Person,
                frozen_copy: None,
            }),
            words: None,
        })
    }
}

#[test]
fn an_ai_seat_without_a_word_list_gets_no_stamp_for_any_word_but_a_machine_seat_keeps_its_way() {
    let (mut door, host, _dir) = rig_for(Arc::new(Unlimited(Acting::Ai)));
    let body = ask(host.connection(), Some("files/list"))
        .to_bytes()
        .unwrap();
    assert!(matches!(door.call(None, body), Err(CallError::Refused)));
    let (mut door, host, _dir) = rig_for(Arc::new(Unlimited(Acting::Machine)));
    let body = ask(host.connection(), Some("files/list"))
        .to_bytes()
        .unwrap();
    assert!(door.call(None, body).is_ok());
}
