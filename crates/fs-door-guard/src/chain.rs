//! The guard chain: the door's own guards first, then the operators the modules brought.
//!
//! Pattern: Chain of Responsibility with conjunctive composition (one "no" wins). The FIRST link is the emergency stop ([`StopGuard`]: every
//! actor, fail closed); then [`Evaluator`] (the door's guards: the compiled floor
//! and every bound guard) and [`ModuleOperators`] (which only tighten). A module operator runs only after the door's own step passed, only
//! for the words and kinds it owns, and any answer but `Yes`, a panic or an overrun of its time bound is a refusal naming it. The door's
//! own "no" is never reached by a module operator, so no operator can change it.
//!
//! Named limit: the time bound of a module operator is MEASURED after it returned (a refusal when it ran over); [`Chain::judge`] itself cannot
//! stop a hanging operator, because it is pure and synchronous. The hard stop is [`Deadline`](crate::Deadline), which runs the whole step on a
//! worker thread and refuses at its ceiling; the door's wiring must call the chain only through it.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Duration;

use crate::module_operator::RequestFacts;
use crate::origin::acting_kind;
use crate::{
    ActorFacts, Evaluator, GuardRegistry, HighWaterMark, ModuleOperators, Passed, RefusalCode,
    Refused, StopGuard, Target, Truth,
};

/// Pattern: Port - how long the step has run. The door makes no clock of its own; the host gives its monotonic reading.
pub trait Stopwatch: Send + Sync {
    /// The time since an arbitrary start, never going back.
    fn elapsed(&self) -> Duration;
}

/// Pattern: Chain of Responsibility - the door's guards, then the modules' operators.
pub struct Chain {
    stop: StopGuard,
    door: Evaluator,
    modules: ModuleOperators,
}

impl Chain {
    /// A chain over the stop guard (the first link, for every actor), the door's evaluator (which holds the compiled floor) and the
    /// module operators.
    #[must_use]
    pub fn new(stop: StopGuard, door: Evaluator, modules: ModuleOperators) -> Self {
        Self {
            stop,
            door,
            modules,
        }
    }

    /// Judge one request: the door's step first (its refusal is final and no module operator runs after it), then every module operator
    /// that applies to `target`, each within its bound; the first refusal wins.
    ///
    /// # Errors
    /// [`Refused`]: the door's refusal as it is, or the module operator that said no, did not answer in time, panicked or could not decide.
    pub fn judge(
        &self,
        registry: &dyn GuardRegistry,
        facts: &dyn ActorFacts,
        mark: &HighWaterMark,
        target: &Target,
        watch: &dyn Stopwatch,
    ) -> Result<Passed, Refused> {
        self.stop.judge(facts, target)?;
        let passed = self.door.evaluate(registry, facts, mark, target)?;
        let acting = acting_kind(facts.actor(), facts.origin_acting(), facts.is_run());
        let request = RequestFacts::new(target, &acting);
        for operator in self.modules.all() {
            if !operator.applies_to(target) {
                continue;
            }
            let started = watch.elapsed();
            let answer = catch_unwind(AssertUnwindSafe(|| operator.judge(&request)));
            let took = watch.elapsed().saturating_sub(started);
            let code = match answer {
                _ if took > operator.bound() => Some(RefusalCode::ModuleTimedOut),
                Err(_) => Some(RefusalCode::ModuleFailed),
                Ok(Truth::Yes) => None,
                Ok(Truth::No) => Some(RefusalCode::ModuleRefused),
                Ok(Truth::Unknown) => Some(RefusalCode::ModuleOpen),
            };
            if let Some(code) = code {
                return Err(Refused::new(operator.by().clone(), code));
            }
        }
        Ok(passed)
    }
}

#[cfg(test)]
#[path = "chain_tests.rs"]
mod tests;
