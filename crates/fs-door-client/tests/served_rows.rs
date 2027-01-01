//! The real door client behind the connector's serve loop: a call reaches the handler only as this client's `Verified`, and every
//! refusal is the same bytes on the wire.

#![cfg(all(unix, fs_os_fake))]

mod support;

use std::sync::{Arc, Mutex};

use fs_connection_local::frame::{read_frame, write_frame};
use fs_connection_local::{
    Accepted, Answer, Audit, CallError, Client, ConnectionFacts, Handler, Message, REFUSED_REPLY,
    accept_with_node,
};
use fs_core_os::PeerFacts;
use fs_core_os::fake::{FakeNode, link_pair};
use fs_core_os::{AwayReason, Link, Refusal};
use fs_door_client::{Verified, serve_host};
use support::{Counter, client, key, parts, peer, sign};

/// A scripted node whose peer is the fixed test peer and runs as the same user as this process.
fn same() -> FakeNode {
    let peer: PeerFacts = peer();
    FakeNode::new(
        Ok(peer.clone()),
        Err(Refusal::Away(AwayReason::NotAnswered)),
    )
    .with_me(peer.user.clone())
}

#[derive(Default)]
struct Callers(Mutex<Vec<String>>);

impl Handler<Verified> for Callers {
    fn handle(&self, call: &Verified, body: &[u8]) -> Answer {
        self.0
            .lock()
            .unwrap()
            .push(call.stamp().caller().canonical());
        Answer::Body(body.to_vec())
    }
}

#[derive(Default)]
struct Reasons(Mutex<Vec<String>>);

impl Audit for Reasons {
    fn refused(&self, _facts: &ConnectionFacts, reason: &dyn std::fmt::Debug) {
        self.0.lock().unwrap().push(format!("{reason:?}"));
    }
    fn declined(&self, _facts: &ConnectionFacts, _code: &str) {}
    fn dropped(&self, _facts: &ConnectionFacts, _why: &fs_connection_local::frame::FrameError) {}
}

fn host() -> (
    Link,
    Arc<Callers>,
    Arc<Reasons>,
    std::thread::JoinHandle<()>,
) {
    let (mine, theirs) = link_pair().unwrap();
    let accepted: Accepted = accept_with_node(&same(), &mine).unwrap();
    let (callers, reasons) = (Arc::new(Callers::default()), Arc::new(Reasons::default()));
    let (c, r) = (callers.clone(), reasons.clone());
    let thread = std::thread::spawn(move || {
        let mut stream = mine;
        let door = client(&Counter::at(200));
        let _ = serve_host(&mut stream, &accepted, &door, &*c, &*r);
    });
    (theirs, callers, reasons, thread)
}

fn stamp_of(connection: fs_connection_local_contract::ConnectionId) -> fs_connection_local::Signed {
    let mut p = parts();
    p.connection = connection;
    sign(&key(), p)
}

#[test]
fn a_call_with_a_stamp_of_this_connection_reaches_the_handler_as_verified() {
    let (stream, callers, _reasons, _thread) = host();
    let mut client = Client::connect(stream).unwrap();
    let stamp = stamp_of(client.connection());
    assert_eq!(client.call(Some(stamp), b"ping".to_vec()).unwrap(), b"ping");
    assert_eq!(*callers.0.lock().unwrap(), ["person:a"]);
}

#[test]
fn a_missing_a_foreign_and_a_forged_stamp_are_the_one_refusal_and_the_handler_is_never_called() {
    let (mut stream, callers, reasons, thread) = host();
    let hello = read_frame(&mut stream).unwrap();
    let id = fs_connection_local::Hello::from_bytes(&hello).unwrap().0;
    let mut forged = stamp_of(id);
    forged.bytes[3] ^= 1;
    let other = fs_connection_local_contract::ConnectionId::from_bytes([0xEE; 16]);
    for stamp in [None, Some(stamp_of(other)), Some(forged)] {
        write_frame(
            &mut stream,
            &Message {
                stamp,
                body: vec![],
            }
            .to_bytes(),
        )
        .unwrap();
        assert_eq!(read_frame(&mut stream).unwrap(), REFUSED_REPLY);
    }
    drop(stream);
    thread.join().unwrap();
    assert!(callers.0.lock().unwrap().is_empty());
    assert_eq!(
        *reasons.0.lock().unwrap(),
        ["Missing", "Connection", "Signature"]
    );
}

#[test]
fn the_client_of_the_connector_sees_a_refusal_and_nothing_more() {
    let (stream, _callers, _reasons, _thread) = host();
    let mut client = Client::connect(stream).unwrap();
    assert!(matches!(client.call(None, vec![]), Err(CallError::Refused)));
}
