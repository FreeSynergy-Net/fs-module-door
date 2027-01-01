//! The fakes of the chain rows: a registry with no guard, a floor, an actor, a stopwatch that jumps, a module operator that can be told what to say.
//!
//! Pattern: Test Double (small hand-written fakes).

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use fs_connection_local_contract::ActorId;
use fs_connection_local_contract::names::{ParticipantName, SeatKind};
use fs_core_value::ObjectId;
use fs_core_value::{CheckedName, CommandWord, KindName, ModuleName};

use std::time::Duration;

use crate::module_operator::RequestFacts;
use crate::{
    ActorFacts, Chain, Evaluator, GuardRegistry, HighWaterMark, ModuleOperators, Stopwatch, Target,
    Truth,
};
use crate::{
    ActorsFloor, Digest, FactsFailure, GuardRef, GuardRevision, InstanceName, ModuleOperator,
    OperatorKind, OperatorRef, PositiveRef, RegistryError, Scope, guard_set_digest,
};

pub(crate) struct Empty;
impl GuardRegistry for Empty {
    fn revision(&self) -> Result<GuardRevision, RegistryError> {
        Ok(GuardRevision::new(1))
    }
    fn bound_count(&self, _: GuardRevision) -> Result<u64, RegistryError> {
        Ok(0)
    }
    fn digest(&self, _: GuardRevision) -> Result<Digest, RegistryError> {
        Ok(guard_set_digest(&[]))
    }
    fn guards(&self, _: GuardRevision, _: &Target) -> Result<Vec<GuardRef>, RegistryError> {
        Ok(Vec::new())
    }
}

pub(crate) struct Floor(pub(crate) Truth);
impl ActorsFloor for Floor {
    fn operator(&self) -> &OperatorRef {
        static_ref()
    }
    fn judge(
        &self,
        _: GuardRevision,
        _: &Target,
        _: &ActorId,
        _: fs_connection_local_contract::Acting,
    ) -> Result<Truth, FactsFailure> {
        Ok(self.0)
    }
}

fn static_ref() -> &'static OperatorRef {
    use std::sync::OnceLock;
    static REF: OnceLock<OperatorRef> = OnceLock::new();
    REF.get_or_init(|| {
        OperatorRef::new(
            OperatorKind::fixed("guard.actors"),
            InstanceName::parse("floor").expect("a name"),
        )
    })
}

pub(crate) struct Who(
    pub(crate) ActorId,
    pub(crate) fs_connection_local_contract::Acting,
);
impl ActorFacts for Who {
    fn actor(&self) -> &ActorId {
        &self.0
    }
    fn origin_acting(&self) -> fs_connection_local_contract::Acting {
        self.1
    }
    fn is_run(&self) -> bool {
        false
    }
    fn holds(&self, _: GuardRevision, _: &PositiveRef) -> Result<Truth, FactsFailure> {
        Ok(Truth::No)
    }
}

pub(crate) fn who() -> Who {
    Who(
        ActorId::seat(
            ParticipantName::parse("ada").expect("a name"),
            SeatKind::parse("ai").expect("a kind"),
        ),
        fs_connection_local_contract::Acting::Ai,
    )
}

/// A stopwatch that moves by `step` at every reading.
pub(crate) struct Steps(Mutex<Duration>, Duration);

impl Steps {
    /// A stopwatch that moves by `step` at every reading.
    pub(crate) fn jumping(step: Duration) -> Self {
        Self(Mutex::new(Duration::ZERO), step)
    }
}
impl Stopwatch for Steps {
    fn elapsed(&self) -> Duration {
        let mut now = self.0.lock().unwrap();
        *now += self.1;
        *now
    }
}

pub(crate) fn quick() -> Steps {
    Steps::jumping(Duration::from_micros(1))
}

pub(crate) fn mark() -> HighWaterMark {
    HighWaterMark::new(GuardRevision::new(1), 0, guard_set_digest(&[]))
}

pub(crate) fn target(word: &str, kind: &str) -> Target {
    let mut id = [0_u8; 16];
    id[6] = 0x70;
    id[8] = 0x80;
    Target::object(
        crate::target::cap_for_tests(word),
        KindName::parse(kind).expect("a kind"),
        ObjectId::from_bytes(id).expect("an id"),
        Vec::new(),
    )
}

pub(crate) fn scope(words: &[&str], kinds: &[&str]) -> Scope {
    Scope::new(
        words
            .iter()
            .map(|w| w.split_once('.').expect("module.word").1)
            .map(|w| CommandWord::parse(w).expect("a word"))
            .collect(),
        kinds
            .iter()
            .map(|k| KindName::parse(k).expect("a kind"))
            .collect(),
    )
}

pub(crate) enum Mode {
    Say(Truth),
    Panic,
    /// Does not return until the flag is set (a module that hangs).
    Hang(Arc<std::sync::atomic::AtomicBool>),
}

pub(crate) struct Op {
    pub(crate) kind: OperatorKind,
    pub(crate) mode: Mode,
    pub(crate) calls: Arc<AtomicU32>,
}

impl ModuleOperator for Op {
    fn kind(&self) -> &OperatorKind {
        &self.kind
    }
    fn judge(&self, _: &RequestFacts<'_>) -> Truth {
        self.calls.fetch_add(1, Ordering::SeqCst);
        match &self.mode {
            Mode::Say(truth) => *truth,
            Mode::Panic => panic!("a module operator that panics"),
            Mode::Hang(release) => {
                while !release.load(Ordering::SeqCst) {
                    std::thread::sleep(std::time::Duration::from_millis(2));
                }
                Truth::Yes
            }
        }
    }
}

pub(crate) fn module() -> ModuleName {
    ModuleName::parse("fs-module-note").expect("a module")
}

pub(crate) fn register(
    ops: &mut ModuleOperators,
    mode: Mode,
    scope: Scope,
    bound: Duration,
) -> Arc<AtomicU32> {
    let calls = Arc::new(AtomicU32::new(0));
    let owns = Scope::new(
        vec![CommandWord::parse("update").expect("a word")],
        vec![KindName::parse("Note").expect("a kind")],
    );
    ops.register(
        module(),
        &owns,
        InstanceName::parse("tighten").expect("a name"),
        scope,
        bound,
        Box::new(Op {
            kind: OperatorKind::fixed("module.note-tighten"),
            mode,
            calls: Arc::clone(&calls),
        }),
    )
    .expect("registered");
    calls
}

pub(crate) const BOUND: Duration = Duration::from_millis(50);

pub(crate) fn chain(floor: Truth, modules: ModuleOperators) -> Chain {
    Chain::new(open_stop(), Evaluator::new(Box::new(Floor(floor))), modules)
}

/// A stop source that answers one state and one age.
pub(crate) struct FixedStop(pub(crate) crate::StopState, pub(crate) Duration);
impl crate::StopSource for FixedStop {
    fn reading(&self) -> Result<crate::StopReading, crate::StopUnreadable> {
        Ok(crate::StopReading {
            state: self.0,
            age: self.1,
            id: 1,
        })
    }
}

/// A stop source that cannot be read (the state is not known yet).
pub(crate) struct UnknownStop;
impl crate::StopSource for UnknownStop {
    fn reading(&self) -> Result<crate::StopReading, crate::StopUnreadable> {
        Err(crate::StopUnreadable)
    }
}

pub(crate) const STOP_CEILING: Duration = Duration::from_secs(3);

pub(crate) fn stop_guard(source: impl crate::StopSource + 'static) -> crate::StopGuard {
    crate::StopGuard::new(
        Box::new(source),
        crate::target::cap_for_tests("guard.reopen"),
        STOP_CEILING,
    )
}

pub(crate) fn open_stop() -> crate::StopGuard {
    stop_guard(FixedStop(crate::StopState::Open, Duration::ZERO))
}
