//! The rows of the deadline: a hanging operator is a refusal at the ceiling, stuck workers are counted and bounded, a good step is not
//! slowed, and the door's own answers pass through unchanged.
//!
//! Pattern: Template Method over the fakes of the chain rows plus one operator that hangs until it is released.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::*;
use crate::{Chain, Evaluator, ModuleOperators, Truth};

use crate::chain_fakes::*;

/// The ceiling of the rows that WAIT for it (a hanging operator): short, so they stay fast.
const CEILING: Duration = Duration::from_millis(60);
/// The ceiling of the rows that must NOT reach it (a dead worker is noticed, a refusal comes at once): long, so a slow runner that
/// needs more than a few milliseconds to unwind a panic or start a thread cannot turn them into a timeout.
const LONG: Duration = Duration::from_secs(5);

fn deadline(ops: ModuleOperators, floor: Truth, max_live: usize) -> Deadline {
    Deadline::with_max_live(Arc::new(chain(floor, ops)), CEILING, max_live).expect("in range")
}

fn deadline_long(ops: ModuleOperators, floor: Truth, max_live: usize) -> Deadline {
    Deadline::with_max_live(Arc::new(chain(floor, ops)), LONG, max_live).expect("in range")
}

fn run(d: &Deadline) -> Result<Passed, Refused> {
    d.judge(
        Arc::new(Empty),
        Arc::new(who()),
        mark(),
        target("note.update", "Note"),
        Arc::new(quick()),
    )
}

fn hanging(release: &Arc<AtomicBool>) -> ModuleOperators {
    let mut ops = ModuleOperators::none();
    register(
        &mut ops,
        Mode::Hang(Arc::clone(release)),
        scope(&["note.update"], &[]),
        BOUND,
    );
    ops
}

fn wait_for(what: impl Fn() -> bool) {
    let until = Instant::now() + Duration::from_secs(5);
    while !what() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(what(), "the condition did not come in time");
}

#[test]
fn a_ceiling_out_of_range_is_refused_never_clamped() {
    let chain = Arc::new(Chain::new(
        open_stop(),
        Evaluator::new(Box::new(Floor(Truth::Yes))),
        ModuleOperators::none(),
    ));
    assert!(Deadline::new(Arc::clone(&chain), Duration::ZERO).is_none());
    assert!(
        Deadline::new(
            Arc::clone(&chain),
            DEADLINE_CEILING + Duration::from_millis(1)
        )
        .is_none()
    );
    assert!(Deadline::with_max_live(Arc::clone(&chain), CEILING, 0).is_none());
    assert!(Deadline::new(chain, DEADLINE_CEILING).is_some());
}

#[test]
fn a_good_step_passes_and_a_doors_no_is_the_doors_own() {
    let ok = deadline(ModuleOperators::none(), Truth::Yes, 2);
    assert!(run(&ok).is_ok());
    let no = deadline(ModuleOperators::none(), Truth::No, 2);
    let refused = run(&no).expect_err("the floor says no");
    assert_eq!(refused.refusal_code(), RefusalCode::FloorRefused);
    assert_eq!(ok.stuck(), 0);
}

#[test]
fn a_hanging_operator_is_a_refusal_at_the_ceiling_and_the_caller_is_free() {
    let release = Arc::new(AtomicBool::new(false));
    let d = deadline(hanging(&release), Truth::Yes, 2);
    let started = Instant::now();
    let refused = run(&d).expect_err("the operator hangs");
    let took = started.elapsed();
    release.store(true, Ordering::SeqCst);
    assert_eq!(refused.refusal_code(), RefusalCode::ModuleTimedOut);
    assert_eq!(refused.by(), &OperatorRef::door());
    assert!(took >= CEILING, "waited the whole ceiling: {took:?}");
    assert!(took < CEILING * 20, "and not much more: {took:?}");
}

#[test]
fn a_worker_that_finishes_late_stops_being_counted_as_stuck() {
    let release = Arc::new(AtomicBool::new(false));
    let d = deadline(hanging(&release), Truth::Yes, 2);
    assert!(run(&d).is_err());
    assert_eq!(d.stuck(), 1);
    release.store(true, Ordering::SeqCst);
    wait_for(|| d.stuck() == 0);
}

#[test]
fn too_many_live_workers_refuse_without_starting_another() {
    let release = Arc::new(AtomicBool::new(false));
    let d = deadline(hanging(&release), Truth::Yes, 2);
    assert!(run(&d).is_err());
    assert!(run(&d).is_err());
    assert_eq!((d.live(), d.stuck()), (2, 2));
    let started = Instant::now();
    let refused = run(&d).expect_err("over the bound");
    assert_eq!(refused.refusal_code(), RefusalCode::ModuleTimedOut);
    assert!(
        started.elapsed() < CEILING,
        "refused at once, no thread and no wait"
    );
    assert_eq!(d.live(), 2, "no third worker was started");
    release.store(true, Ordering::SeqCst);
    wait_for(|| d.live() == 0 && d.stuck() == 0);
    assert!(run(&d).is_ok(), "the door answers again");
}

#[test]
fn many_callers_at_once_never_pass_the_bound_of_live_workers() {
    let release = Arc::new(AtomicBool::new(false));
    let mut ops = ModuleOperators::none();
    let calls = register(
        &mut ops,
        Mode::Hang(Arc::clone(&release)),
        scope(&["note.update"], &[]),
        BOUND,
    );
    let bound = 3;
    let d = Arc::new(deadline(ops, Truth::Yes, bound));
    let peak = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let callers: Vec<_> = (0..16)
        .map(|_| {
            let (d, peak) = (Arc::clone(&d), Arc::clone(&peak));
            std::thread::spawn(move || {
                let answer = run(&d);
                peak.fetch_max(d.live(), Ordering::SeqCst);
                answer
            })
        })
        .collect();
    for caller in callers {
        let refused = caller.join().expect("no panic").expect_err("all refused");
        assert_eq!(refused.refusal_code(), RefusalCode::ModuleTimedOut);
    }
    assert!(
        peak.load(Ordering::SeqCst) <= bound,
        "live workers passed the bound"
    );
    assert!(
        calls.load(Ordering::SeqCst) as usize <= bound,
        "more operator calls than the bound: {}",
        calls.load(Ordering::SeqCst)
    );
    release.store(true, Ordering::SeqCst);
    wait_for(|| d.live() == 0 && d.stuck() == 0);
}

#[test]
fn a_worker_that_panics_after_its_deadline_still_gives_its_slot_back() {
    // The stopwatch holds the worker until released and then panics: the worker is stuck (late), then dies.
    struct Hold(Arc<AtomicBool>);
    impl Stopwatch for Hold {
        fn elapsed(&self) -> Duration {
            while !self.0.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(2));
            }
            panic!("the stopwatch panics late")
        }
    }
    let release = Arc::new(AtomicBool::new(false));
    let mut ops = ModuleOperators::none();
    register(
        &mut ops,
        Mode::Say(Truth::Yes),
        scope(&["note.update"], &[]),
        BOUND,
    );
    let d = deadline(ops, Truth::Yes, 1);
    let refused = d
        .judge(
            Arc::new(Empty),
            Arc::new(who()),
            mark(),
            target("note.update", "Note"),
            Arc::new(Hold(Arc::clone(&release))),
        )
        .expect_err("held past the ceiling");
    assert_eq!(refused.refusal_code(), RefusalCode::ModuleTimedOut);
    assert_eq!((d.live(), d.stuck()), (1, 1));
    release.store(true, Ordering::SeqCst);
    wait_for(|| d.live() == 0 && d.stuck() == 0);
    assert!(run(&d).is_ok(), "the slot is free again");
}

#[test]
fn a_panic_of_a_module_operator_stays_the_chains_own_refusal() {
    let mut ops = ModuleOperators::none();
    register(&mut ops, Mode::Panic, scope(&["note.update"], &[]), BOUND);
    let d = deadline_long(ops, Truth::Yes, 2);
    let refused = run(&d).expect_err("the operator panics");
    assert_eq!(refused.refusal_code(), RefusalCode::ModuleFailed);
    assert_ne!(
        refused.by(),
        &OperatorRef::door(),
        "it names the operator, not the door"
    );
    assert_eq!(d.stuck(), 0);
}

#[test]
fn a_panic_outside_the_operators_is_a_refusal_not_a_hang() {
    // The chain catches the panic of a module operator itself; a panic of the host's stopwatch is outside that, and kills the worker.
    struct Boom;
    impl Stopwatch for Boom {
        fn elapsed(&self) -> Duration {
            panic!("the stopwatch panics")
        }
    }
    let mut ops = ModuleOperators::none();
    register(
        &mut ops,
        Mode::Say(Truth::Yes),
        scope(&["note.update"], &[]),
        BOUND,
    );
    let d = deadline_long(ops, Truth::Yes, 2);
    let started = Instant::now();
    let refused = d
        .judge(
            Arc::new(Empty),
            Arc::new(who()),
            mark(),
            target("note.update", "Note"),
            Arc::new(Boom),
        )
        .expect_err("the worker died");
    assert_eq!(refused.refusal_code(), RefusalCode::GuardFailed);
    assert!(
        started.elapsed() < LONG,
        "the dead worker is noticed before the ceiling"
    );
    assert_eq!(d.stuck(), 0);
}
