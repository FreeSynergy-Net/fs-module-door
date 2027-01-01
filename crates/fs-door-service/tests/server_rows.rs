//! Rows of the door socket: what the door signs comes from ITS measurement of the asking process, never from the ask; and a stamp
//! made there is the stamp a host accepts, on the connection and for the peer it was made for.

#![cfg(all(unix, fs_os_fake))]

mod support;

use std::sync::{Arc, Mutex};

use fs_connection_local::Stamper as _;
use fs_connection_local::{
    Answer, Audit, CallError, Client, ConnectionFacts, Handler, Message, accept_with_node,
};
use fs_connection_local_contract::Acting;
use fs_connection_local_contract::ConnectionId;
use fs_connection_local_contract::names::HostName;
use fs_core_os::PeerFacts;
use fs_core_os::fake::{FakeNode, link_pair};
use fs_core_os::{AwayReason, Link, Refusal};
use fs_core_value::CheckedName;
use fs_core_value::Reference;
use fs_door_client::{Ask, DoorClient, DoorStamper, Reason, Verified, request_stamp, serve_host};
use fs_door_service::{DoorKey, Minter, Seated, Seats, serve_door};
use support::{Counter, No, Yes, peer, private_dir};

/// A scripted node whose peer is `peer` and runs as the same user as this process.
fn fixed(peer: PeerFacts) -> FakeNode {
    FakeNode::new(
        Ok(peer.clone()),
        Err(Refusal::Away(AwayReason::NotAnswered)),
    )
    .with_me(peer.user.clone())
}

/// The door knows ONE process: the one with these peer facts is `person:a` acting as a person.
struct Known(PeerFacts);

impl Seats for Known {
    fn seat_of(&self, connection: &ConnectionFacts) -> Option<Seated> {
        (connection.peer == self.0).then(|| Seated {
            caller: Reference::parse("person:a").unwrap(),
            acting: Acting::Person,
            seat: None,
            home: None,
            audiences: Vec::new(),
            principal: None,
            words: None,
        })
    }
}

#[derive(Default)]
struct Log(Mutex<Vec<String>>);

impl Audit for Log {
    fn refused(&self, _facts: &ConnectionFacts, reason: &dyn std::fmt::Debug) {
        self.0.lock().unwrap().push(format!("{reason:?}"));
    }
    fn declined(&self, _facts: &ConnectionFacts, code: &str) {
        self.0.lock().unwrap().push(format!("declined {code}"));
    }
    fn dropped(&self, _facts: &ConnectionFacts, _why: &fs_connection_local::frame::FrameError) {}
}

struct Echo;

impl Handler<Verified> for Echo {
    fn handle(&self, call: &Verified, body: &[u8]) -> Answer {
        Answer::Body([call.stamp().caller().canonical().as_bytes(), b":", body].concat())
    }
}

struct Fixture {
    asker: Client<Link>,
    host: Client<Link>,
    log: Arc<Log>,
    _dir: tempfile::TempDir,
}

/// A door that knows `known`, asked by a process measured as `asking`; a host whose socket measures its peer as `host_sees`.
fn fixture(allow: bool, known: PeerFacts, asking: PeerFacts, host_sees: PeerFacts) -> Fixture {
    let (counter, dir) = (Counter::at(200), private_dir());
    let key = DoorKey::create(dir.path()).unwrap();
    let public = key.public();
    let minter = Minter::new(key, counter.clone(), std::time::Duration::from_secs(300), 3).unwrap();
    let (door_end, asker_end) = link_pair().unwrap();
    let accepted = accept_with_node(&fixed(asking), &door_end).unwrap();
    let log = Arc::new(Log::default());
    let door_log = log.clone();
    std::thread::spawn(move || {
        let mut stream = door_end;
        let seats = Known(known);
        let _ = if allow {
            serve_door(&mut stream, &accepted, &minter, &seats, &Yes, &*door_log)
        } else {
            serve_door(
                &mut stream,
                &accepted,
                &minter,
                &seats,
                &No("not-allowed"),
                &*door_log,
            )
        };
    });
    let (host_end, caller_end) = link_pair().unwrap();
    let host_accepted = accept_with_node(&fixed(host_sees), &host_end).unwrap();
    std::thread::spawn(move || {
        let mut stream = host_end;
        let door = DoorClient::new(public, "host-x", counter);
        let _ = serve_host(&mut stream, &host_accepted, &door, &Echo, &Log::default());
    });
    Fixture {
        asker: Client::connect(asker_end).unwrap(),
        host: Client::connect(caller_end).unwrap(),
        log,
        _dir: dir,
    }
}

fn ask_for(connection: ConnectionId) -> Vec<u8> {
    Ask {
        audience: HostName::parse("host-x").unwrap(),
        connection,
        delegated: None,
        run: None,
        word: None,
    }
    .to_bytes()
    .unwrap()
}

fn stamp_of(answer: &[u8]) -> fs_connection_local::Signed {
    Message::from_bytes(answer).unwrap().stamp.unwrap()
}

#[test]
fn a_known_process_gets_a_stamp_that_its_host_accepts() {
    let mut f = fixture(true, peer(), peer(), peer());
    let answer = f.asker.call(None, ask_for(f.host.connection())).unwrap();
    let reply = f
        .host
        .call(Some(stamp_of(&answer)), b"hi".to_vec())
        .unwrap();
    assert_eq!(reply, b"person:a:hi");
}

#[test]
fn a_process_the_door_does_not_know_gets_nothing() {
    let other = PeerFacts {
        pid: peer().pid + 1,
        ..peer()
    };
    let mut f = fixture(true, peer(), other.clone(), other);
    assert!(matches!(
        f.asker.call(None, ask_for(f.host.connection())),
        Err(CallError::Refused)
    ));
    assert_eq!(*f.log.0.lock().unwrap(), ["declined peer-unknown"]);
}

#[test]
fn a_no_of_the_decider_is_the_one_refusal_and_its_code_only_in_the_audit() {
    let mut f = fixture(false, peer(), peer(), peer());
    assert!(matches!(
        f.asker.call(None, ask_for(f.host.connection())),
        Err(CallError::Refused)
    ));
    assert_eq!(*f.log.0.lock().unwrap(), ["declined not-allowed"]);
}

#[test]
fn an_ask_that_is_not_the_layout_is_refused() {
    let mut f = fixture(true, peer(), peer(), peer());
    let mut long = ask_for(f.host.connection());
    long.push(0);
    for bad in [vec![], vec![2], long] {
        assert!(matches!(f.asker.call(None, bad), Err(CallError::Refused)));
    }
    assert_eq!(*f.log.0.lock().unwrap(), ["declined ask-unreadable"; 3]);
}

#[test]
fn the_peer_in_the_stamp_is_what_the_door_measured_so_a_host_that_sees_another_process_refuses_it()
{
    let other = PeerFacts {
        pid: peer().pid + 1,
        ..peer()
    };
    let mut f = fixture(true, peer(), peer(), other);
    let answer = f.asker.call(None, ask_for(f.host.connection())).unwrap();
    assert!(matches!(
        f.host.call(Some(stamp_of(&answer)), vec![]),
        Err(CallError::Refused)
    ));
}

#[test]
fn a_stamp_asked_for_another_connection_id_is_no_use_on_this_one() {
    let mut f = fixture(true, peer(), peer(), peer());
    let answer = f
        .asker
        .call(None, ask_for(ConnectionId::from_bytes([0xEE; 16])))
        .unwrap();
    assert!(matches!(
        f.host.call(Some(stamp_of(&answer)), vec![]),
        Err(CallError::Refused)
    ));
}

#[test]
fn an_ask_reads_back_as_written_and_nothing_else() {
    let ask = Ask {
        audience: HostName::parse("host-x").unwrap(),
        connection: ConnectionId::from_bytes([5; 16]),
        delegated: Some(Reference::parse("person:b").unwrap()),
        run: None,
        word: None,
    };
    assert_eq!(Ask::from_bytes(&ask.to_bytes().unwrap()), Some(ask.clone()));
    let mut with_tail = ask.to_bytes().unwrap();
    with_tail.push(1);
    assert!(Ask::from_bytes(&with_tail).is_none());
    let mut other_version = ask.to_bytes().unwrap();
    other_version[0] = 2;
    assert!(Ask::from_bytes(&other_version).is_none());
    assert!(Ask::from_bytes(&[]).is_none());
}

fn ask_of(connection: ConnectionId) -> Ask {
    Ask::from_bytes(&ask_for(connection)).unwrap()
}

#[test]
fn request_stamp_is_the_host_side_call_and_its_stamp_is_accepted_by_the_host() {
    let mut f = fixture(true, peer(), peer(), peer());
    let signed = request_stamp(&mut f.asker, &ask_of(f.host.connection())).unwrap();
    assert_eq!(
        f.host.call(Some(signed), b"hi".to_vec()).unwrap(),
        b"person:a:hi"
    );
}

#[test]
fn request_stamp_gives_the_one_refusal_when_the_door_says_no() {
    let mut f = fixture(false, peer(), peer(), peer());
    let refused = request_stamp(&mut f.asker, &ask_of(f.host.connection())).unwrap_err();
    assert_eq!(refused.audit_reason(), Reason::Asked);
    assert_eq!(refused.to_string(), "refused");
}

#[test]
fn the_door_stamper_gives_the_stamp_a_host_accepts_and_ignores_the_body() {
    let mut f = fixture(true, peer(), peer(), peer());
    let mut stamper = DoorStamper::new(f.asker, HostName::parse("host-x").unwrap());
    let signed = stamper
        .stamp(f.host.connection(), b"any bytes of a call")
        .unwrap();
    assert_eq!(
        f.host.call(Some(signed), b"hi".to_vec()).unwrap(),
        b"person:a:hi"
    );
}

#[test]
fn the_door_stamper_gives_none_when_the_door_says_no() {
    let f = fixture(false, peer(), peer(), peer());
    let mut stamper = DoorStamper::new(f.asker, HostName::parse("host-x").unwrap());
    assert!(stamper.stamp(f.host.connection(), b"x").is_none());
    assert!(
        f.log
            .0
            .lock()
            .unwrap()
            .iter()
            .any(|line| line.contains("Asked") || line.contains("declined"))
    );
}
