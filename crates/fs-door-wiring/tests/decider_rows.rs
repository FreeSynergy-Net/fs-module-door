//! Rows of the real decider of the door: the audience the seat record allows, the guard chain under a deadline of its own, the first
//! start from the compiled floor alone, and every failure declining.

#![cfg(unix)]

mod support;

use std::time::Duration;

use fs_connection_local_contract::{Acting, ActorId};
use fs_core_value::CheckedName as _;
use fs_door_guard::{GroupName, PositiveRef};
use fs_door_service::Declined;
use fs_door_wiring_kit::InMemoryRights;
use support::{decide, decider, person, plain, request, with_guard};

#[test]
fn the_first_start_with_an_empty_registry_mints_for_a_person_from_the_floor_alone() {
    let ask = request(Acting::Person, "person:a", "host-x");
    assert_eq!(decide(&plain(), &ask, Acting::Person), Ok(()));
}

#[test]
fn an_audience_the_seat_record_does_not_name_declines_before_the_guard_and_the_peer_is_never_measured_here()
 {
    // The audiences travel with the request (from the one measurement that made the seat): another host is refused, and so is a
    // request that carries none. The decider owns no image measurement and no records, so it cannot measure the peer a second time.
    let ask = request(Acting::Person, "person:a", "host-y");
    assert_eq!(
        decide(&plain(), &ask, Acting::Person),
        Err(Declined("audience-not-allowed"))
    );
    let mut none = request(Acting::Person, "person:a", "host-x");
    none.audiences.clear();
    assert_eq!(
        decide(&plain(), &none, Acting::Person),
        Err(Declined("audience-not-allowed"))
    );
    let mut widened = request(Acting::Person, "person:a", "host-y");
    widened.audiences.push(widened.audience.clone());
    assert_eq!(decide(&plain(), &widened, Acting::Person), Ok(()));
}

#[test]
fn an_unreadable_rights_source_and_a_source_that_hangs_decline() {
    let group = GroupName::parse("staff").unwrap();
    let guard = with_guard(PositiveRef::MemberOf(group));
    let ask = request(Acting::Person, "person:a", "host-x");
    let unreadable = decider(
        guard.clone(),
        InMemoryRights {
            unreadable: true,
            ..InMemoryRights::default()
        },
        Duration::from_secs(2),
    );
    assert_eq!(
        decide(&unreadable, &ask, Acting::Person),
        Err(Declined("chain-refused"))
    );
    let hanging = decider(
        guard,
        InMemoryRights {
            delay: Some(Duration::from_millis(600)),
            ..InMemoryRights::default()
        },
        Duration::from_millis(50),
    );
    assert_eq!(
        decide(&hanging, &ask, Acting::Person),
        Err(Declined("chain-timeout"))
    );
}

#[test]
fn no_default_right_a_member_guard_refuses_whoever_the_source_does_not_list() {
    let group = GroupName::parse("staff").unwrap();
    let ask = request(Acting::Person, "person:a", "host-x");
    let nobody = decider(
        with_guard(PositiveRef::MemberOf(group.clone())),
        InMemoryRights::default(),
        Duration::from_secs(2),
    );
    assert_eq!(
        decide(&nobody, &ask, Acting::Person),
        Err(Declined("chain-refused"))
    );
    let listed = decider(
        with_guard(PositiveRef::MemberOf(group)),
        InMemoryRights {
            members: vec![ActorId::Person(person("person:a"))],
            ..InMemoryRights::default()
        },
        Duration::from_secs(2),
    );
    assert_eq!(decide(&listed, &ask, Acting::Person), Ok(()));
}

#[cfg(fs_os_fake)]
#[test]
fn the_stopwatch_runs_on_the_boot_clock_and_a_node_without_a_clock_ends_the_time_at_once() {
    use fs_core_os::fake::FakeNode;
    use fs_core_os::{AwayReason, Refusal};
    use fs_core_time::{BootId, Ticks};
    use fs_door_wiring::BootWatch;
    let boot = BootId::parse("0192f5a0-7b1c-7cde-8f00-123456789abd").unwrap();
    let at = |ms: u64| Ok((boot.clone(), Ticks::since_boot(Duration::from_millis(ms))));
    // A clock that stands still: no time has passed.
    let still = FakeNode::new(FakeNode::peer_gone(), at(500));
    let watch = BootWatch::start_on(&still);
    assert_eq!(watch.elapsed_on(&still), Duration::ZERO);
    // A clock that moved on by 70 ms: exactly that.
    let later = FakeNode::new(FakeNode::peer_gone(), at(570));
    assert_eq!(watch.elapsed_on(&later), Duration::from_millis(70));
    // A node whose clock is away: the longest time, so the deadline of the chain is over and the mint declines.
    let away = FakeNode::new(
        FakeNode::peer_gone(),
        Err(Refusal::Away(AwayReason::NoSuspendCount)),
    );
    assert_eq!(BootWatch::start_on(&away).elapsed_on(&away), Duration::MAX);
    assert_eq!(watch.elapsed_on(&away), Duration::MAX);
}
