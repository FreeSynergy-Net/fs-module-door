//! Rows of the human-only rule and of delegation at the mint: a person acting whose chain a person started passes a human-only guard;
//! an AI, a machine and every run (whatever the principal) are refused; a delegated request passes for both persons or not at all.

#![cfg(unix)]

mod support;

use std::time::Duration;

use fs_connection_local_contract::{Acting, ActorId};
use fs_door_guard::PositiveRef;
use fs_door_service::Declined;
use fs_door_wiring_kit::InMemoryRights;
use support::{decide, decider, person, reference, request, with_guard};

#[test]
fn a_human_only_guard_passes_a_person_and_refuses_an_ai_a_machine_and_a_run_whatever_the_principal()
{
    let registry = with_guard(PositiveRef::Human);
    let d = decider(registry, InMemoryRights::default(), Duration::from_secs(2));
    assert_eq!(
        decide(
            &d,
            &request(Acting::Person, "person:a", "host-x"),
            Acting::Person
        ),
        Ok(())
    );
    for (acting, origin) in [
        (Acting::Ai, Acting::Ai),
        (Acting::Machine, Acting::Machine),
        // a run that a person started is not the person acting
        (Acting::Run, Acting::Person),
        (Acting::Run, Acting::Ai),
    ] {
        let ask = request(
            acting,
            "urn:uuid:0192f5a0-7b1c-7cde-8f00-0000000000a1",
            "host-x",
        );
        assert_eq!(
            decide(&d, &ask, origin),
            Err(Declined("chain-refused")),
            "{acting:?}/{origin:?}"
        );
    }
}

#[test]
fn a_delegated_request_must_pass_for_the_delegate_and_for_the_person_delegated_for() {
    let a = ActorId::Person(person("person:a"));
    let c = ActorId::Person(person("person:c"));
    let only_a = decider(
        with_guard(PositiveRef::Listed(vec![a.clone()])),
        InMemoryRights::default(),
        Duration::from_secs(2),
    );
    let mut ask = request(Acting::Person, "person:a", "host-x");
    assert_eq!(decide(&only_a, &ask, Acting::Person), Ok(()));
    ask.delegated = Some(reference("person:c"));
    assert_eq!(
        decide(&only_a, &ask, Acting::Person),
        Err(Declined("chain-refused")),
        "the person delegated for is not listed"
    );
    let both = decider(
        with_guard(PositiveRef::Listed(vec![a, c])),
        InMemoryRights::default(),
        Duration::from_secs(2),
    );
    assert_eq!(decide(&both, &ask, Acting::Person), Ok(()));
}
