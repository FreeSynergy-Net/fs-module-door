//! Shared fakes and builders of the stamp rows: a counter, a made-up door key, a stamp and its signature.

#![allow(dead_code)]

use fs_core_os::ProcessStart;
use fs_core_os::UserId;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ed25519_dalek::{Signer, SigningKey};
use fs_connection_local::{ConnectionFacts, Signed};
use fs_connection_local_contract::Acting;
use fs_connection_local_contract::ConnectionId;
use fs_connection_local_contract::Stamp;
use fs_connection_local_contract::StampParts;
use fs_connection_local_contract::canonical::{DOMAIN_TAG, encode};
use fs_connection_local_contract::names::HostName;
use fs_core_os::PeerFacts;
use fs_core_time::{BootId, Ticks, TicksSource};
use fs_core_value::CheckedName;
use fs_core_value::Reference;
use fs_door_client::{DoorClient, Refused};

pub fn ms(millis: u64) -> Ticks {
    Ticks::since_boot(Duration::from_millis(millis))
}

pub struct Counter(pub Mutex<(Option<BootId>, Option<Ticks>)>);

impl Counter {
    pub fn at(secs: u64) -> Arc<Self> {
        Arc::new(Self(Mutex::new((
            BootId::parse("boot-1").ok(),
            Some(ms(secs * 1000)),
        ))))
    }
    pub fn set(&self, secs: u64) {
        self.0.lock().unwrap().1 = Some(ms(secs * 1000));
    }
}

impl TicksSource for Counter {
    fn read(&self) -> Option<(BootId, Ticks)> {
        let state = self.0.lock().unwrap();
        Some((state.0.clone()?, state.1?))
    }
}

/// A user of this family for the rows: the Unix number, or on Windows the security identifier `S-1-5-<n>` made from its bytes.
pub fn user(n: u32) -> UserId {
    #[cfg(unix)]
    {
        UserId::from_unix_uid(n)
    }
    #[cfg(not(unix))]
    {
        let mut sid = vec![1_u8, 1, 0, 0, 0, 0, 0, 5];
        sid.extend_from_slice(&n.to_le_bytes());
        UserId::from_sid(&sid).unwrap()
    }
}

pub fn peer() -> PeerFacts {
    PeerFacts {
        user: user(1000),
        pid: 42,
        started: ProcessStart::from_raw(5),
    }
}

pub fn conn() -> ConnectionId {
    ConnectionId::from_bytes([9; 16])
}

pub fn key() -> SigningKey {
    SigningKey::from_bytes(&[7; 32])
}

pub fn parts() -> StampParts {
    StampParts {
        caller: Reference::parse("person:a").unwrap(),
        acting: Acting::Person,
        seat: None,
        delegated: None,
        principal: Reference::parse("person:a").unwrap(),
        origin_acting: Acting::Person,
        origin_seat: None,
        audience: HostName::parse("host-x").unwrap(),
        home: None,
        peer: peer(),
        connection: conn(),
        boot: BootId::parse("boot-1").unwrap(),
        issued: ms(100_000),
        expiry: ms(400_000),
        rights_epoch: 3,
        word: None,
        program: None,
        nonce: vec![1; 16],
        protected: Vec::new(),
    }
}

pub fn sign(with: &SigningKey, parts: StampParts) -> Signed {
    let bytes = encode(&Stamp::from_parts(parts)).unwrap();
    let mut message = DOMAIN_TAG.as_bytes().to_vec();
    message.extend_from_slice(&bytes);
    Signed {
        bytes,
        signature: with.sign(&message).to_bytes(),
    }
}

pub fn facts() -> ConnectionFacts {
    ConnectionFacts {
        connection: conn(),
        peer: peer(),
    }
}

pub fn client(counter: &Arc<Counter>) -> DoorClient {
    DoorClient::new(key().verifying_key(), "host-x", counter.clone())
}

pub fn reason<T>(result: Result<T, Refused>) -> fs_door_client::Reason {
    result
        .err()
        .expect("the call must be refused")
        .audit_reason()
}
