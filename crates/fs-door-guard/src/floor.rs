//! The compiled floor every step has.
//!
//! Pattern: Strategy handed in at construction - the step type cannot be built without one.

use crate::GuardRevision;
use crate::Truth;

use fs_connection_local_contract::Acting;

use super::{FactsFailure, OperatorRef, Target};
use fs_connection_local_contract::ActorId;

/// Pattern: Strategy - the compiled actors guard (G6): always applies, can only say yes, no or open, and is AND-ed with every
/// guard that data built. A guard of data can only ADD to it; data can never replace or skip it. It is handed to
/// [`Evaluator::new`](super::Evaluator::new), so building a step without it is impossible by type.
pub trait ActorsFloor: Send + Sync {
    /// Which operator this floor is (named in its refusals).
    fn operator(&self) -> &OperatorRef;

    /// The floor's answer for `actor` acting on `target`, read at `rev`; only `Yes` passes. `origin` is the kind of the actor that started the
    /// chain: a floor that decides about an AI or a machine reads it, not the actor id (a run is not a seat).
    ///
    /// # Errors
    /// [`FactsFailure`]: the door refuses.
    fn judge(
        &self,
        rev: GuardRevision,
        target: &Target,
        actor: &ActorId,
        origin: Acting,
    ) -> Result<Truth, FactsFailure>;
}
