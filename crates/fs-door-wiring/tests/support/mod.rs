//! The fixtures of the rows of the real decider: a seat record, a request, a registry with one guard, a decider over them.

#![allow(dead_code)]

use fs_core_os::ProcessStart;
use fs_core_os::UserId;
use std::sync::Arc;
use std::time::Duration;

use fs_connection_local_contract::names::{HostName, ParticipantName};
use fs_connection_local_contract::{Acting, ConnectionId};
use fs_core_os::PeerFacts;
use fs_core_value::{CheckedName as _, PartyKind, PersonRef, Reference};
use fs_door_guard::{
    BindingLevel, Chain, Deadline, Evaluator, Guard, GuardBody, GuardFamily, GuardRef, GuardTree,
    ModuleOperators, OperatorRef, PositiveRef,
};
use fs_door_service::{Decider, Declined, MintRequest};
use fs_door_wiring::{ChainDecider, ImageId, MintFloor, SeatRecord};
use fs_door_wiring_kit::{InMemoryRecords, InMemoryRights, TestRegistry, open_stop_guard};

pub fn peer() -> PeerFacts {
    PeerFacts {
        user: UserId::from_unix_uid(1000),
        pid: 42,
        started: ProcessStart::from_raw(5),
    }
}

pub fn image() -> ImageId {
    ImageId {
        path: "/usr/bin/tool".to_owned(),
        device: 1,
        inode: 7,
    }
}

pub fn reference(text: &str) -> Reference {
    Reference::parse(text).unwrap()
}

pub fn host(name: &str) -> HostName {
    HostName::parse(name).unwrap()
}

pub fn person(text: &str) -> PersonRef {
    PersonRef {
        id: reference(text),
        kind: PartyKind::Person,
        frozen_copy: None,
    }
}

pub fn records(audiences: &[&str]) -> InMemoryRecords {
    InMemoryRecords {
        records: vec![SeatRecord {
            uid: 1000,
            image: image(),
            caller: reference("person:a"),
            acting: Acting::Person,
            seat: Some(ParticipantName::parse("seat-a").unwrap()),
            home: None,
            principal: None,
            audiences: audiences.iter().map(|name| host(name)).collect(),
        }],
        input_images: vec![image()],
        broken: false,
    }
}

pub fn request(acting: Acting, caller: &str, audience: &str) -> MintRequest {
    MintRequest {
        caller: reference(caller),
        acting,
        seat: Some(ParticipantName::parse("seat-a").unwrap()),
        delegated: None,
        audience: host(audience),
        audiences: vec![host("host-x")],
        home: None,
        principal: Some(person("person:a")),
        peer: peer(),
        connection: ConnectionId::from_bytes([9; 16]),
        word: None,
        program: None,
    }
}

pub fn decider(registry: TestRegistry, rights: InMemoryRights, wait: Duration) -> ChainDecider {
    let chain = Chain::new(
        open_stop_guard(),
        Evaluator::new(Box::new(MintFloor::new())),
        ModuleOperators::none(),
    );
    let deadline = Deadline::new(Arc::new(chain), wait).unwrap();
    let mark = registry.mark();
    ChainDecider::new(deadline, Arc::new(registry), Arc::new(rights), mark).unwrap()
}

pub fn plain() -> ChainDecider {
    decider(
        TestRegistry::default(),
        InMemoryRights::default(),
        Duration::from_secs(2),
    )
}

pub fn guard_of(base: PositiveRef) -> GuardRef {
    GuardRef::new(
        OperatorRef::door(),
        GuardFamily::Actors,
        BindingLevel::Kind,
        GuardBody::Tree(Guard::new(GuardTree::Leaf(base)).unwrap()),
    )
}

pub fn with_guard(base: PositiveRef) -> TestRegistry {
    TestRegistry {
        revision: 1,
        guards: vec![guard_of(base)],
    }
}

pub fn decide(decider: &ChainDecider, ask: &MintRequest, origin: Acting) -> Result<(), Declined> {
    decider.decide(ask, origin, 3)
}
