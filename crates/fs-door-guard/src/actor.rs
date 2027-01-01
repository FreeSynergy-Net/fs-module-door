//! Who acts, as a guard lists them: a person or a seat, never a bare name.
//!
//! Pattern: Value Object over a closed set - the actor is `fs_connection_local_contract::ActorId` (person or seat); this file makes it from a fact of the
//! door and from the stored text of a guard, ONCE. The two kinds cannot be mistaken for one another.

use fs_connection_local_contract::ActorId;
use fs_connection_local_contract::names::{ParticipantName, SeatKind};
use fs_core_value::CheckedName;
use fs_core_value::{PartyKind, PersonRef, Reference, ValueProblem};

use super::GuardProblem;

/// A person actor. By RULE only the door calls this with its seat fact; a caller's claim about who it is never reaches it. The value is
/// already parsed (its id is a [`Reference`], normalised once), the frozen copy is dropped (it is no part of who somebody is), and two
/// spellings of one person are ONE actor.
///
/// # Errors
/// `NotInList`: the party kind is not [`PartyKind::Person`] (a profile, group or organization does not act).
pub fn person_actor(who: PersonRef) -> Result<ActorId, ValueProblem> {
    if who.kind != PartyKind::Person {
        return Err(ValueProblem::NotInList);
    }
    Ok(ActorId::Person(PersonRef {
        frozen_copy: None,
        ..who
    }))
}

/// Pattern: Value Object - an actor as a STORED guard writes it: a variant tag and the text of the parts, not parsed yet.
/// [`Guard::from_stored`](super::Guard::from_stored) parses it ONCE; an unknown tag or a part that does not parse refuses the
/// whole guard.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoredActor {
    /// A person: the id text of the reference (any spelling the `Reference` normalisation accepts).
    Person {
        /// The id text.
        id: String,
    },
    /// A seat: the participant name and the kind of the seat.
    Seat {
        /// The participant name.
        name: String,
        /// The seat kind word.
        kind: String,
    },
    /// A tag this build does not know (a newer writer, or an edit outside the editor): refused at load.
    Unknown {
        /// The tag as stored.
        tag: String,
    },
}

impl StoredActor {
    /// The stored form of a seat named `name` of the kind `kind`.
    #[must_use]
    pub fn seat(name: &str, kind: &str) -> Self {
        Self::Seat {
            name: name.to_owned(),
            kind: kind.to_owned(),
        }
    }

    /// The stored form of a person with the id text `id`.
    #[must_use]
    pub fn person(id: &str) -> Self {
        Self::Person { id: id.to_owned() }
    }

    /// Parse once: the actor, or the problem that refuses the guard.
    pub(crate) fn parse(&self) -> Result<ActorId, GuardProblem> {
        match self {
            Self::Person { id } => {
                let id = Reference::parse(id).map_err(|_| GuardProblem::BadActor)?;
                person_actor(PersonRef {
                    id,
                    kind: PartyKind::Person,
                    frozen_copy: None,
                })
                .map_err(|_| GuardProblem::BadActor)
            }
            Self::Seat { name, kind } => {
                let name = ParticipantName::parse(name).map_err(|_| GuardProblem::BadActor)?;
                let kind = SeatKind::parse(kind).map_err(|_| GuardProblem::BadActor)?;
                Ok(ActorId::seat(name, kind))
            }
            Self::Unknown { .. } => Err(GuardProblem::UnknownActor),
        }
    }

    /// The stored form of a parsed actor (the canonical text).
    pub(crate) fn of(actor: &ActorId) -> Self {
        match actor {
            ActorId::Person(who) => Self::Person {
                id: who.id.canonical(),
            },
            ActorId::Seat { name, kind, .. } => Self::seat(name.as_str(), kind.as_str()),
            _ => Self::Unknown {
                tag: "unknown".to_owned(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seat_named_like_a_person_is_not_that_person() {
        let seat = StoredActor::seat("ada", "ai").parse().expect("a seat");
        let person = StoredActor::person("urn:uuid:018f0000-0000-7000-8000-000000000001")
            .parse()
            .expect("a person");
        assert_ne!(seat, person);
    }

    #[test]
    fn two_spellings_of_one_person_are_one_actor() {
        let lower = StoredActor::person("urn:uuid:018f0000-0000-7000-8000-00000000000a");
        let upper = StoredActor::person("URN:UUID:018F0000-0000-7000-8000-00000000000A");
        assert_eq!(lower.parse(), upper.parse());
        assert!(lower.parse().is_ok());
    }

    #[test]
    fn only_a_person_kind_acts_and_the_copy_is_dropped() {
        let id = Reference::parse("urn:uuid:018f0000-0000-7000-8000-000000000001").expect("an id");
        let group = PersonRef {
            id,
            kind: PartyKind::Group,
            frozen_copy: None,
        };
        assert!(person_actor(group).is_err());
    }

    #[test]
    fn an_unknown_tag_and_a_bad_part_refuse() {
        let unknown = StoredActor::Unknown {
            tag: "robot".to_owned(),
        };
        assert_eq!(unknown.parse(), Err(GuardProblem::UnknownActor));
        assert_eq!(
            StoredActor::seat("Not A Name", "ai").parse(),
            Err(GuardProblem::BadActor)
        );
        assert_eq!(
            StoredActor::person("not an iri").parse(),
            Err(GuardProblem::BadActor)
        );
    }

    #[test]
    fn the_stored_text_round_trips() {
        let stored = StoredActor::person("URN:UUID:018F0000-0000-7000-8000-00000000000A");
        let actor = stored.parse().expect("a person");
        assert_eq!(
            StoredActor::of(&actor),
            StoredActor::person("urn:uuid:018f0000-0000-7000-8000-00000000000a")
        );
    }
}
