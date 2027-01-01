//! What the mint decision knows about an actor: the facts the guard asks, read through a read-only port.
//!
//! Pattern: Adapter (the guard's `ActorFacts` over the `RightsSource` port). A fact that is not known is `Unknown`, never `Yes`.

use std::sync::Arc;

use fs_connection_local_contract::{Acting, ActorId};
use fs_door_guard::{ActorFacts, FactsFailure, GuardRevision, PositiveRef, Truth};

/// The rights of actors, READ-ONLY, read at ONE registry revision. No default right: what the source does not say is not a right.
pub trait RightsSource: Send + Sync {
    /// Whether `base` holds for `actor` at `rev`.
    ///
    /// # Errors
    /// [`FactsFailure`] when the fact cannot be read; the door declines.
    fn holds(
        &self,
        rev: GuardRevision,
        actor: &ActorId,
        base: &PositiveRef,
    ) -> Result<Truth, FactsFailure>;
}

/// The facts of one mint decision: who asks, the kind of the actor that started the chain, whether the stamp is a run, and where the
/// rights come from.
pub struct MintFacts {
    actor: ActorId,
    origin: Acting,
    is_run: bool,
    rights: Arc<dyn RightsSource>,
}

impl MintFacts {
    /// The facts of `actor` with the given origin; `is_run` is true exactly for a run stamp.
    #[must_use]
    pub fn new(
        actor: ActorId,
        origin: Acting,
        is_run: bool,
        rights: Arc<dyn RightsSource>,
    ) -> Self {
        Self {
            actor,
            origin,
            is_run,
            rights,
        }
    }
}

impl ActorFacts for MintFacts {
    fn actor(&self) -> &ActorId {
        &self.actor
    }

    fn origin_acting(&self) -> Acting {
        self.origin
    }

    fn is_run(&self) -> bool {
        self.is_run
    }

    fn holds(&self, rev: GuardRevision, base: &PositiveRef) -> Result<Truth, FactsFailure> {
        // "A human" is the stamp's own fact, never a right of a source: a person acting, whose chain a person started, and not a run.
        if matches!(base, PositiveRef::Human) {
            let human = self.origin == Acting::Person
                && !self.is_run
                && matches!(self.actor, ActorId::Person(_));
            return Ok(if human { Truth::Yes } else { Truth::No });
        }
        self.rights.holds(rev, &self.actor, base)
    }
}
