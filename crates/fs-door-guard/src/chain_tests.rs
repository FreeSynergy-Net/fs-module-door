//! The rows of the chain: the door's no is final, a module operator only tightens, stays in its scope and its bound.
//!
//! Pattern: Template Method over small fakes (a registry with no guard, a floor, an actor, a stopwatch that jumps).

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use super::*;
use crate::chain_fakes::*;
use crate::{GuardProblem, InstanceName, OperatorKind, Scope};
use fs_core_value::CheckedName;
use std::sync::atomic::AtomicU32;

#[test]
fn the_doors_no_is_final_and_no_module_operator_runs_after_it() {
    let mut ops = ModuleOperators::none();
    let calls = register(
        &mut ops,
        Mode::Say(Truth::Yes),
        scope(&["note.update"], &[]),
        BOUND,
    );
    let refused = chain(Truth::No, ops)
        .judge(
            &Empty,
            &who(),
            &mark(),
            &target("note.update", "Note"),
            &quick(),
        )
        .expect_err("the floor says no");
    assert_eq!(refused.refusal_code(), RefusalCode::FloorRefused);
    assert_eq!(
        calls.load(Ordering::SeqCst),
        0,
        "a module operator never saw it"
    );
}

#[test]
fn a_module_operator_that_says_yes_changes_nothing_and_one_that_says_no_refuses() {
    let t = target("note.update", "Note");
    let alone = chain(Truth::Yes, ModuleOperators::none())
        .judge(&Empty, &who(), &mark(), &t, &quick())
        .expect("passes");
    let mut ops = ModuleOperators::none();
    register(
        &mut ops,
        Mode::Say(Truth::Yes),
        scope(&["note.update"], &[]),
        BOUND,
    );
    let with = chain(Truth::Yes, ops)
        .judge(&Empty, &who(), &mark(), &t, &quick())
        .expect("passes");
    assert_eq!(alone, with, "a yes adds nothing: the same pass");

    let mut ops = ModuleOperators::none();
    register(
        &mut ops,
        Mode::Say(Truth::No),
        scope(&["note.update"], &[]),
        BOUND,
    );
    let refused = chain(Truth::Yes, ops)
        .judge(&Empty, &who(), &mark(), &t, &quick())
        .expect_err("tightened");
    assert_eq!(refused.refusal_code(), RefusalCode::ModuleRefused);
    assert_eq!(refused.by().kind().to_string(), "module.note-tighten");
}

#[test]
fn undecided_panicking_and_slow_operators_are_refusals() {
    let t = target("note.update", "Note");
    for (mode, code) in [
        (Mode::Say(Truth::Unknown), RefusalCode::ModuleOpen),
        (Mode::Panic, RefusalCode::ModuleFailed),
    ] {
        let mut ops = ModuleOperators::none();
        register(&mut ops, mode, scope(&["note.update"], &[]), BOUND);
        let refused = chain(Truth::Yes, ops)
            .judge(&Empty, &who(), &mark(), &t, &quick())
            .expect_err("refused");
        assert_eq!(refused.refusal_code(), code);
    }
    let mut ops = ModuleOperators::none();
    register(
        &mut ops,
        Mode::Say(Truth::Yes),
        scope(&["note.update"], &[]),
        BOUND,
    );
    let slow = Steps::jumping(Duration::from_millis(80));
    let refused = chain(Truth::Yes, ops)
        .judge(&Empty, &who(), &mark(), &t, &slow)
        .expect_err("over its bound");
    assert_eq!(refused.refusal_code(), RefusalCode::ModuleTimedOut);
}

#[test]
fn an_operator_is_asked_only_about_the_words_and_kinds_in_its_scope() {
    let mut ops = ModuleOperators::none();
    let calls = register(
        &mut ops,
        Mode::Say(Truth::No),
        scope(&["note.update"], &[]),
        BOUND,
    );
    let other = target("task.update", "Task");
    let passed = chain(Truth::Yes, ops).judge(&Empty, &who(), &mark(), &other, &quick());
    assert!(
        passed.is_ok(),
        "another module's word is not this operator's business"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[test]
fn registration_refuses_an_empty_scope_a_foreign_scope_and_a_bound_outside_the_floors() {
    let owns = scope(&["note.update"], &["Note"]);
    let mut ops = ModuleOperators::none();
    let mut try_with = |scope: Scope, bound: Duration| {
        ops.register(
            module(),
            &owns,
            InstanceName::parse("x").expect("a name"),
            scope,
            bound,
            Box::new(Op {
                kind: OperatorKind::fixed("module.note-tighten"),
                mode: Mode::Say(Truth::Yes),
                calls: Arc::new(AtomicU32::new(0)),
            }),
        )
    };
    assert_eq!(
        try_with(Scope::default(), BOUND),
        Err(GuardProblem::EmptyScope)
    );
    assert_eq!(
        try_with(scope(&["note.close"], &[]), BOUND),
        Err(GuardProblem::ScopeNotOwned)
    );
    assert_eq!(
        try_with(scope(&["note.update"], &["Task"]), BOUND),
        Err(GuardProblem::ScopeNotOwned)
    );
    assert_eq!(
        try_with(scope(&["note.update"], &[]), Duration::ZERO),
        Err(GuardProblem::BoundOutOfRange)
    );
    assert_eq!(
        try_with(scope(&["note.update"], &[]), Duration::from_secs(60)),
        Err(GuardProblem::BoundOutOfRange)
    );
    assert_eq!(try_with(scope(&["note.update"], &["Note"]), BOUND), Ok(()));
}
