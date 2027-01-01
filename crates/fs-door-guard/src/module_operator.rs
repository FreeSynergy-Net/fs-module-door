//! The operators a module brings: they can only tighten.
//!
//! Pattern: Strategy (the module's own check) + Specification (its scope, checked at registration). A module operator applies only to the
//! words and kinds its module OWNS (no module can refuse another module's work), sees only read-only facts of the request (never the stamp,
//! never a secret field), has a time bound from data with a floor and a ceiling in code, and runs AFTER the door's own guards, so it can
//! never turn a door "no" into anything else. It can add a "no", never loosen: its answer is `Yes` (nothing added) or anything else (refused).

use std::time::Duration;

use fs_connection_local_contract::names::SeatKind;
use fs_core_value::{CommandWord, KindName, ModuleName};

use crate::{GuardProblem, InstanceName, OperatorKind, OperatorRef, Target, Truth};

/// The shortest time bound a module operator may be given.
pub const BOUND_FLOOR: Duration = Duration::from_millis(1);
/// The longest time bound a module operator may be given.
pub const BOUND_CEILING: Duration = Duration::from_secs(2);

/// Who acts, as a module operator may see it: a person, or a seat of a kind. Never a name, never the stamp.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActingKind {
    /// A person.
    Person,
    /// A seat (an AI, a bot) of this kind.
    Seat(SeatKind),
    /// A run that a PERSON started: not that person acting, so it never meets a human-only rule. (A run that an AI or a machine started is told as a
    /// seat of that kind.)
    Run,
}

/// Pattern: Value Object - the read-only facts of one request a module operator gets: what is asked (the target) and what kind of actor asks.
/// There is no stamp, no argument and no secret field in it, by construction.
#[derive(Clone, Copy, Debug)]
pub struct RequestFacts<'a> {
    target: &'a Target,
    acting: &'a ActingKind,
}

impl<'a> RequestFacts<'a> {
    /// The facts of a request.
    #[must_use]
    pub fn new(target: &'a Target, acting: &'a ActingKind) -> Self {
        Self { target, acting }
    }

    /// What is asked.
    #[must_use]
    pub fn target(&self) -> &Target {
        self.target
    }

    /// What kind of actor asks.
    #[must_use]
    pub fn acting(&self) -> &ActingKind {
        self.acting
    }
}

/// Pattern: Strategy - the check a module contributes. Pure and synchronous: the same facts give the same answer, nothing is written, nothing
/// is read from outside; the door's own deadline around the step is the hard stop.
pub trait ModuleOperator: Send + Sync {
    /// Which kind of operator this is (named in a refusal).
    fn kind(&self) -> &OperatorKind;

    /// `Yes`: this operator adds no "no". Anything else (`No`, `Unknown`) refuses; there is no way to say "pass" over a door's no.
    fn judge(&self, facts: &RequestFacts<'_>) -> Truth;
}

/// Pattern: Value Object - the words and kinds a module owns (from its signed catalog) or an operator asks to be applied to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scope {
    words: Vec<CommandWord>,
    kinds: Vec<KindName>,
}

impl Scope {
    /// A scope over `words` and `kinds`.
    #[must_use]
    pub fn new(words: Vec<CommandWord>, kinds: Vec<KindName>) -> Self {
        Self { words, kinds }
    }

    fn is_empty(&self) -> bool {
        self.words.is_empty() && self.kinds.is_empty()
    }

    /// Whether every word and kind of `inner` is in this scope.
    fn holds(&self, inner: &Self) -> bool {
        inner.words.iter().all(|w| self.words.contains(w))
            && inner.kinds.iter().all(|k| self.kinds.contains(k))
    }

    /// Whether the request is one of the words of `module` or one of the kinds of this scope: a word of another module is never covered.
    fn covers(&self, module: &ModuleName, target: &Target) -> bool {
        let capability = target.capability_word();
        (capability.module() == module && self.words.contains(capability.word()))
            || self.kinds.contains(target.kind())
    }
}

/// One registered module operator.
pub struct Registered {
    module: ModuleName,
    by: OperatorRef,
    scope: Scope,
    bound: Duration,
    operator: Box<dyn ModuleOperator>,
}

impl Registered {
    /// The operator as a refusal names it.
    #[must_use]
    pub fn by(&self) -> &OperatorRef {
        &self.by
    }

    pub(crate) fn applies_to(&self, target: &Target) -> bool {
        self.scope.covers(&self.module, target)
    }

    pub(crate) fn bound(&self) -> Duration {
        self.bound
    }

    pub(crate) fn judge(&self, facts: &RequestFacts<'_>) -> Truth {
        self.operator.judge(facts)
    }

    /// The module this operator belongs to.
    #[must_use]
    pub fn module(&self) -> &ModuleName {
        &self.module
    }
}

/// Pattern: Registry - the module operators the door knows, in the order they were registered.
#[derive(Default)]
pub struct ModuleOperators {
    list: Vec<Registered>,
}

impl ModuleOperators {
    /// No module operator.
    #[must_use]
    pub fn none() -> Self {
        Self::default()
    }

    /// Register `operator` of `module`: it applies to `scope`, which must lie inside what the module `owns`, within `bound`.
    ///
    /// # Errors
    /// `EmptyScope`, `ScopeNotOwned` (it would reach another module's words or kinds) or `BoundOutOfRange` (data below the floor or above the
    /// ceiling is refused, never clamped).
    pub fn register(
        &mut self,
        module: ModuleName,
        owns: &Scope,
        instance: InstanceName,
        scope: Scope,
        bound: Duration,
        operator: Box<dyn ModuleOperator>,
    ) -> Result<(), GuardProblem> {
        if scope.is_empty() {
            return Err(GuardProblem::EmptyScope);
        }
        if !owns.holds(&scope) {
            return Err(GuardProblem::ScopeNotOwned);
        }
        if bound < BOUND_FLOOR || bound > BOUND_CEILING {
            return Err(GuardProblem::BoundOutOfRange);
        }
        let by = OperatorRef::new(operator.kind().clone(), instance);
        self.list.push(Registered {
            module,
            by,
            scope,
            bound,
            operator,
        });
        Ok(())
    }

    /// The registered operators, in order.
    #[must_use]
    pub fn all(&self) -> &[Registered] {
        &self.list
    }
}
