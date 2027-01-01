//! Rows of the emergency stop: fail closed at every doubt, one word passes, the seats-only scope spares persons.
//!
//! Pattern: Table of rows over a fixed stop source.

use std::time::Duration;

use fs_connection_local_contract::ActorId;
use fs_connection_local_contract::names::ParticipantName;
use fs_core_value::{CheckedName, PartyKind, PersonRef, Reference};

use super::*;
use crate::Chain;
use crate::chain_fakes::*;

struct Facts(ActorId, fs_connection_local_contract::Acting, bool);
impl ActorFacts for Facts {
    fn actor(&self) -> &ActorId {
        &self.0
    }
    fn origin_acting(&self) -> fs_connection_local_contract::Acting {
        self.1
    }
    fn is_run(&self) -> bool {
        self.2
    }
    fn holds(
        &self,
        _: crate::GuardRevision,
        _: &crate::PositiveRef,
    ) -> Result<crate::Truth, crate::FactsFailure> {
        Ok(crate::Truth::No)
    }
}

fn person_facts(run: bool) -> Facts {
    Facts(
        ActorId::Person(PersonRef {
            id: Reference::parse("person:a").expect("a reference"),
            kind: PartyKind::Person,
            frozen_copy: None,
        }),
        fs_connection_local_contract::Acting::Person,
        run,
    )
}

fn seat_facts() -> Facts {
    let _ = ParticipantName::parse("ada").expect("a name");
    Facts(who().0, fs_connection_local_contract::Acting::Ai, false)
}

fn stopped(scope: StopScope) -> StopGuard {
    stop_guard(FixedStop(StopState::Stopped(scope), Duration::ZERO))
}

fn code(result: Result<(), Refused>) -> Option<RefusalCode> {
    result.err().map(|refused| refused.refusal_code())
}

#[test]
fn an_open_stop_lets_every_actor_pass() {
    let work = target("note.update", "Note");
    assert_eq!(code(open_stop().judge(&person_facts(false), &work)), None);
    assert_eq!(code(open_stop().judge(&seat_facts(), &work)), None);
}

#[test]
fn a_pulled_stop_refuses_every_actor_and_every_word_but_the_reopen() {
    let guard = stopped(StopScope::All);
    let work = target("note.update", "Note");
    for facts in [person_facts(false), person_facts(true), seat_facts()] {
        assert_eq!(code(guard.judge(&facts, &work)), Some(RefusalCode::Stopped));
    }
    let reopen = target("guard.reopen", "Guard");
    assert_eq!(code(guard.judge(&person_facts(false), &reopen)), None);
}

#[test]
fn the_reopen_word_does_not_pass_for_a_run_a_seat_or_the_stop_word() {
    let guard = stopped(StopScope::All);
    let reopen = target("guard.reopen", "Guard");
    assert_eq!(
        code(guard.judge(&person_facts(true), &reopen)),
        Some(RefusalCode::Stopped)
    );
    assert_eq!(
        code(guard.judge(&seat_facts(), &reopen)),
        Some(RefusalCode::Stopped)
    );
    assert_eq!(
        code(guard.judge(&person_facts(false), &target("guard.stop", "Guard"))),
        Some(RefusalCode::Stopped)
    );
}

#[test]
fn the_seats_scope_holds_back_seats_and_runs_and_spares_a_person() {
    let guard = stopped(StopScope::Seats);
    let work = target("note.update", "Note");
    assert_eq!(code(guard.judge(&person_facts(false), &work)), None);
    assert_eq!(
        code(guard.judge(&seat_facts(), &work)),
        Some(RefusalCode::Stopped)
    );
    assert_eq!(
        code(guard.judge(&person_facts(true), &work)),
        Some(RefusalCode::Stopped)
    );
}

#[test]
fn a_state_that_cannot_be_read_is_a_stop_and_so_is_a_state_older_than_the_ceiling() {
    let work = target("note.update", "Note");
    assert_eq!(
        code(stop_guard(UnknownStop).judge(&person_facts(false), &work)),
        Some(RefusalCode::StopUnreadable)
    );
    let stale = stop_guard(FixedStop(
        StopState::Open,
        STOP_CEILING + Duration::from_millis(1),
    ));
    assert_eq!(
        code(stale.judge(&person_facts(false), &work)),
        Some(RefusalCode::StopStale)
    );
    let on_the_edge = stop_guard(FixedStop(StopState::Open, STOP_CEILING));
    assert_eq!(code(on_the_edge.judge(&person_facts(false), &work)), None);
}

#[test]
fn the_stop_is_the_first_link_of_the_chain_before_the_floor() {
    let chain = Chain::new(
        stopped(StopScope::All),
        crate::Evaluator::new(Box::new(Floor(crate::Truth::Yes))),
        crate::ModuleOperators::none(),
    );
    let refused = chain
        .judge(
            &Empty,
            &person_facts(false),
            &mark(),
            &target("note.update", "Note"),
            &quick(),
        )
        .unwrap_err();
    assert_eq!(refused.refusal_code(), RefusalCode::Stopped);
    assert_eq!(refused.by(), &OperatorRef::door());
}
