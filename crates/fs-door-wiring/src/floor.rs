//! The compiled floor of the mint decision.
//!
//! Pattern: Strategy (the actors floor the evaluator cannot be built without). Data guards can only add to it.

use fs_connection_local_contract::{Acting, ActorId};
use fs_core_value::CheckedName as _;
use fs_door_guard::{ActorsFloor, FactsFailure, GuardRevision, OperatorRef, Target, Truth};

/// The floor of a mint: a person, or a seat of kind `ai` or `machine`, may be judged further; any other actor (a seat kind this code
/// does not know) is `Unknown`, which refuses. No right is given here: a stamp is only the identity, the words are judged at the hosts.
pub struct MintFloor {
    operator: OperatorRef,
}

impl MintFloor {
    /// The floor, named as the door's own.
    #[must_use]
    pub fn new() -> Self {
        Self {
            operator: OperatorRef::door(),
        }
    }
}

impl Default for MintFloor {
    fn default() -> Self {
        Self::new()
    }
}

impl ActorsFloor for MintFloor {
    fn operator(&self) -> &OperatorRef {
        &self.operator
    }

    fn judge(
        &self,
        _rev: GuardRevision,
        _target: &Target,
        actor: &ActorId,
        origin: Acting,
    ) -> Result<Truth, FactsFailure> {
        // A run is never an origin: if one arrives it is refused.
        if origin == Acting::Run {
            return Ok(Truth::No);
        }
        Ok(match actor {
            ActorId::Person(_) => Truth::Yes,
            ActorId::Seat { kind, .. } if matches!(kind.as_str(), "ai" | "machine") => Truth::Yes,
            _ => Truth::Unknown,
        })
    }
}
