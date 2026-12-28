//! The guard of the door: a filter in security mode, its registry and the step that passes or refuses.
//!
//! * [`Guard`] - its OWN sealed type (no extension): a [`GuardTree`] of positive bases ([`PositiveRef`]) joined by AND, OR and
//!   "at least k of n". There is NO NOT, XOR, NAND, NOR, implication or deny-list: they cannot be written, and the stored form
//!   ([`StoredTree`], which can hold them) is refused whole at load ([`Guard::from_stored`]). [`Guard::new`] is the one validator.
//! * Three values: a guard answers [`Truth`]; at the top only `Yes` passes, `No` and `Unknown` refuse.
//! * [`GuardRegistry`] (and [`GuardRegistryAsync`]) - the bound guards at ONE revision, with [`HighWaterMark`] against vanished
//!   guards; every error, unknown kind, panic and timeout is a refusal.
//! * [`Evaluator`] - the pure step: the compiled [`ActorsFloor`] and every bound guard at capability, kind and object level are
//!   AND-ed (refuse wins). It gives a [`Passed`], bound to target, revision and actor, used once by the acting step.
//! * [`Chain`] - the door's own step first (its refusal is final), then the module operators ([`ModuleOperators`]): they only tighten,
//!   see only read-only facts of their own words and kinds, and any answer but a yes refuses. [`Refused`] names the operator and a code
//!   for the audit; what the caller outside the door hears is the one equal refusal, decided by the door's wiring and never by this crate.
//!
//! Pattern: Specification (the guard) + Repository (the registry) + Template Method (the step). Deviation: the guard is a closed
//! type, not a flag on a filter, so data cannot switch security mode off.

mod actor;
mod base;
mod bounds;
mod chain;
#[cfg(test)]
mod chain_fakes;
mod deadline;
mod digest;
mod digest_value;
mod evaluate;
mod facts;
mod floor;
mod guard;
mod guard_revision;
mod mark;
mod mark_source;
mod module_operator;
mod names;
mod operator_kind;
mod operator_ref;
mod origin;
mod passed;
mod plain;
mod problem;
mod refusal;
mod registry;
mod stop;
mod target;
mod tree;
mod truth;

pub use actor::{StoredActor, person_actor};
pub use base::PositiveRef;
pub use bounds::{DEFAULT_MAX_DEPTH, DEFAULT_MAX_LISTED, DEFAULT_MAX_NODES, GuardBounds};
pub use chain::{Chain, Stopwatch};
pub use deadline::{DEADLINE_CEILING, Deadline, MAX_LIVE_DEFAULT};
pub use digest::guard_set_digest;
pub use digest_value::Digest;
pub use evaluate::Evaluator;
pub use facts::{ActorFacts, FactsFailure};
pub use floor::ActorsFloor;
pub use guard::Guard;
pub use guard_revision::GuardRevision;
pub use mark::HighWaterMark;
pub use mark_source::{MarkReadError, MarkReading, MarkSource, MarkSourceAsync, ReadyMarkSource};
pub use module_operator::{
    ActingKind, BOUND_CEILING, BOUND_FLOOR, ModuleOperator, ModuleOperators, Registered,
    RequestFacts, Scope,
};
pub use names::{GroupName, InstanceName, MarkName};
pub use operator_kind::{OPERATOR_KIND_MAX, OperatorKind};
pub use operator_ref::OperatorRef;
pub use origin::at_ai_ceiling;
pub use passed::Passed;
pub use problem::{Connective, GuardProblem};
pub use refusal::{Differed, RefusalCode, Refused};
pub use registry::{
    BindingLevel, GuardBody, GuardFamily, GuardRef, GuardRegistry, GuardRegistryAsync, Reading,
    ReadyRegistry, RegistryError,
};
pub use stop::{StopGuard, StopReading, StopScope, StopSource, StopState, StopUnreadable};
pub use target::{Capability, Target};
pub use tree::{GuardTree, StoredBase, StoredTree};
pub use truth::Truth;
