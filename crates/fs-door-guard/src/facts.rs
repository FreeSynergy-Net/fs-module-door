//! The facts about the acting participant.
//!
//! Pattern: Adapter - the door reads facts through this trait, at ONE registry revision.

use crate::GuardRevision;
use crate::Truth;

use fs_connection_local_contract::Acting;

use super::PositiveRef;
use fs_connection_local_contract::ActorId;

/// Why a fact could not be read.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FactsFailure {
    /// The facts cannot be read.
    Unreadable,
    /// The facts did not come in time.
    TimedOut,
}

/// Pattern: Adapter - what is known about ONE participant, read at the registry revision `rev` the step took (never "now": a
/// revoke after that revision is seen by the next step). A fact that is not known answers `Open`, never `Yes`.
pub trait ActorFacts: Send + Sync {
    /// The participant these facts are about; the pass is bound to it.
    fn actor(&self) -> &ActorId;

    /// The kind of the actor that STARTED the chain: the `origin_acting` of the verified stamp (for a stamp that is not a run it is the
    /// `acting` of the stamp; for a run it is the kind copied from the parent). Read THIS for every decision about an AI or a machine, never
    /// the `acting` of the stamp. There is no default: an implementor must say it.
    fn origin_acting(&self) -> Acting;

    /// Whether the stamp is a RUN stamp (`acting` is `Run`): the door fills it from the verified stamp. A run that a person started has a
    /// person's origin and a person as principal, but it is not the person acting: it never meets a human-only rule. There is no default.
    fn is_run(&self) -> bool;

    /// Whether `base` holds for the actor at `rev`. [`PositiveRef::Listed`] is decided by the door itself and never asked here.
    ///
    /// # Errors
    /// [`FactsFailure`] when the fact cannot be read; the door refuses.
    fn holds(&self, rev: GuardRevision, base: &PositiveRef) -> Result<Truth, FactsFailure>;
}
