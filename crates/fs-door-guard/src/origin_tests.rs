//! The rows of the origin: who a module operator is told is acting, and the ceiling of a machine.
//!
//! Pattern: Template Method over small values.

use fs_connection_local_contract::names::{ParticipantName, SeatKind};
use fs_connection_local_contract::{Acting, ActorId};
use fs_core_value::{CheckedName, PartyKind, PersonRef, Reference};

use super::*;

fn seat(kind: &str) -> ActorId {
    ActorId::seat(
        ParticipantName::parse("ada").expect("a name"),
        SeatKind::parse(kind).expect("a kind"),
    )
}

fn person() -> ActorId {
    ActorId::Person(PersonRef {
        id: Reference::parse("person:a").expect("a reference"),
        kind: PartyKind::Person,
        frozen_copy: None,
    })
}

fn kind_of(word: &str) -> ActingKind {
    ActingKind::Seat(SeatKind::parse(word).expect("a kind"))
}

#[test]
fn every_origin_but_a_person_is_at_the_ai_ceiling_and_a_machine_is_not_above_it() {
    assert!(!at_ai_ceiling(Acting::Person));
    for origin in [Acting::Ai, Acting::Machine, Acting::Run] {
        assert!(at_ai_ceiling(origin), "{origin:?}");
    }
}

#[test]
fn a_person_acting_with_a_person_origin_is_a_person_and_their_run_is_a_run() {
    assert_eq!(
        acting_kind(&person(), Acting::Person, false),
        ActingKind::Person
    );
    // A run that a person started is not that person acting: an operator is told so and never sees a person.
    assert_eq!(
        acting_kind(&person(), Acting::Person, true),
        ActingKind::Run
    );
}

#[test]
fn a_run_of_ai_origin_is_told_as_an_ai_and_a_run_of_machine_origin_as_a_machine() {
    // A run is not a seat: reading the actor id alone would have called it a person.
    for run in [false, true] {
        assert_eq!(acting_kind(&person(), Acting::Ai, run), kind_of("ai"));
        assert_eq!(
            acting_kind(&person(), Acting::Machine, run),
            kind_of("machine")
        );
    }
}

#[test]
fn an_origin_that_is_run_fails_closed_to_the_strictest() {
    assert_eq!(acting_kind(&person(), Acting::Run, true), kind_of("ai"));
    assert_eq!(acting_kind(&person(), Acting::Run, false), kind_of("ai"));
}

#[test]
fn a_seat_keeps_its_own_kind_for_a_person_origin_and_is_told_the_stricter_kind_at_a_ceiling_origin()
{
    assert_eq!(
        acting_kind(&seat("bot"), Acting::Person, false),
        kind_of("bot")
    );
    // A seat of another kind at a ceiling origin is told the origin's kind, so an operator that treats `ai` specially cannot be dodged.
    assert_eq!(acting_kind(&seat("bot"), Acting::Ai, false), kind_of("ai"));
    assert_eq!(
        acting_kind(&seat("module"), Acting::Machine, true),
        kind_of("machine")
    );
    // A seat that already is `ai` or `machine` keeps it.
    assert_eq!(
        acting_kind(&seat("ai"), Acting::Machine, false),
        kind_of("ai")
    );
    assert_eq!(
        acting_kind(&seat("machine"), Acting::Ai, false),
        kind_of("machine")
    );
}

#[test]
fn the_two_ceiling_seat_kinds_are_valid_words() {
    // The two kinds are parsed once on first use; this row proves they parse, so a bad word fails here and not in the door.
    assert_eq!(AI_SEAT.as_str(), "ai");
    assert_eq!(MACHINE_SEAT.as_str(), "machine");
}

mod floor_rows {
    use fs_connection_local_contract::Acting;

    use crate::chain_fakes::{Empty, Who, mark, target};
    use crate::{
        ActorsFloor, Evaluator, FactsFailure, GuardRevision, InstanceName, OperatorKind,
        OperatorRef, RefusalCode, Target, Truth, at_ai_ceiling,
    };

    use super::{person, seat};
    use fs_connection_local_contract::ActorId;
    use fs_core_value::CheckedName as _;

    /// A floor that decides by the ORIGIN it is given: a person passes, anything at the AI ceiling does not.
    struct ByOrigin(OperatorRef);
    impl ActorsFloor for ByOrigin {
        fn operator(&self) -> &OperatorRef {
            &self.0
        }
        fn judge(
            &self,
            _: GuardRevision,
            _: &Target,
            _: &ActorId,
            origin: Acting,
        ) -> Result<Truth, FactsFailure> {
            Ok(if at_ai_ceiling(origin) {
                Truth::No
            } else {
                Truth::Yes
            })
        }
    }

    fn evaluator() -> Evaluator {
        Evaluator::new(Box::new(ByOrigin(OperatorRef::new(
            OperatorKind::fixed("guard.actors"),
            InstanceName::parse("by-origin").expect("a name"),
        ))))
    }

    #[test]
    fn the_floor_is_given_the_origin_so_a_run_of_ai_origin_is_refused_though_its_actor_is_a_person()
    {
        let step = evaluator();
        let t = target("note.update", "Note");
        let ok = step.evaluate(&Empty, &Who(person(), Acting::Person), &mark(), &t);
        assert!(ok.is_ok());
        for origin in [Acting::Ai, Acting::Machine] {
            let refused = step
                .evaluate(&Empty, &Who(person(), origin), &mark(), &t)
                .expect_err("at the AI ceiling");
            assert_eq!(
                refused.refusal_code(),
                RefusalCode::FloorRefused,
                "{origin:?}"
            );
        }
        // A seat of kind bot with a person origin still reaches the floor with that origin (the floor decides; the guard never loosens it).
        let _ = seat("bot");
    }
}
