//! Rows of the plan approval over the consent prompt: only the Accept answer of the prompt approves; everything else, a missing surface,
//! a plan key that is not pinned and a timeout included, is "not approved", and the prompt is not even shown for an unpinned key.
//!
//! Pattern: Test rows over a scripted trusted surface (the compositor draws in production).

#![cfg(unix)]

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use fs_core_door_keys::Focus;
use fs_core_door_service::{Approval as _, PlanView};
use fs_core_door_wiring::{Input, PinCheck, PromptApproval, Sitting, TrustedSurface};
use fs_core_format_shortcut::{Platform, Shortcut};
use fs_core_os::PlanId;
use fs_core_value::Reference;

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn key(name: &str) -> Input {
    Input::Key {
        key: Shortcut::parse(name).unwrap(),
        repeat: false,
        down_before_drawn: false,
    }
}

struct Script(VecDeque<(Input, Duration)>);

impl Sitting for Script {
    fn drawn_at(&self) -> Duration {
        Duration::ZERO
    }
    fn next(&mut self, _until: Duration) -> Option<(Input, Duration)> {
        self.0.pop_front()
    }
}

/// A surface that plays one script and counts how often it was asked to draw.
struct Surface {
    script: Mutex<Option<Vec<(Input, Duration)>>>,
    shown: Arc<AtomicU32>,
}

impl TrustedSurface for Surface {
    type Sitting = Script;
    fn show(&self, _: &Reference, _: &PlanId, _: &PlanView) -> Option<Script> {
        self.shown.fetch_add(1, Ordering::SeqCst);
        self.script
            .lock()
            .unwrap()
            .take()
            .map(|events| Script(events.into()))
    }
}

struct Pinned(bool);
impl PinCheck for Pinned {
    fn plan_key_is_pinned(&self) -> bool {
        self.0
    }
}

fn view() -> PlanView {
    PlanView {
        package: "tasks".to_owned(),
        version: "1.2.3".to_owned(),
        source: "repo-a".to_owned(),
        digest: "00".repeat(32),
    }
}

/// Plays `script` and returns the answer and how often the prompt was drawn.
fn run(script: Option<Vec<(Input, Duration)>>, pinned: bool) -> (bool, u32) {
    let shown = Arc::new(AtomicU32::new(0));
    let approval = PromptApproval::new(
        Surface {
            script: Mutex::new(script),
            shown: shown.clone(),
        },
        Pinned(pinned),
        Platform::Linux,
        Duration::from_secs(30),
    );
    let said = approval.approves(
        &Reference::parse("person:a").unwrap(),
        &PlanId::of_plan(b"x"),
        &view(),
    );
    (said, shown.load(Ordering::SeqCst))
}

#[test]
fn tab_to_accept_wait_the_guard_time_and_enter_approves() {
    // Tab at 100 ms moves the focus to Accept and starts its guard (750 ms); Enter at 200 ms is too early and does nothing; Enter at
    // 900 ms is after the guard and approves.
    let script = vec![
        (key("Tab"), ms(100)),
        (key("Enter"), ms(200)),
        (key("Enter"), ms(900)),
    ];
    assert_eq!(run(Some(script), true), (true, 1));
}

#[test]
fn enter_on_the_deny_button_and_escape_both_refuse() {
    assert_eq!(run(Some(vec![(key("Enter"), ms(900))]), true), (false, 1));
    assert_eq!(run(Some(vec![(key("Escape"), ms(10))]), true), (false, 1));
}

#[test]
fn a_held_key_a_repeat_and_an_early_pointer_never_approve() {
    let held = Input::Key {
        key: Shortcut::parse("Enter").unwrap(),
        repeat: false,
        down_before_drawn: true,
    };
    let repeat = Input::Key {
        key: Shortcut::parse("Enter").unwrap(),
        repeat: true,
        down_before_drawn: false,
    };
    let early = Input::Pointer {
        button: Focus::Accept,
        started_before_drawn: false,
    };
    let script = vec![
        (key("Tab"), ms(100)),
        (held, ms(1000)),
        (repeat, ms(1100)),
        (early, ms(300)),
    ];
    assert_eq!(run(Some(script), true), (false, 1));
}

#[test]
fn an_accept_pointer_press_after_the_guard_approves_and_one_that_began_before_the_draw_does_not() {
    let late = |before| Input::Pointer {
        button: Focus::Accept,
        started_before_drawn: before,
    };
    assert_eq!(run(Some(vec![(late(false), ms(900))]), true), (true, 1));
    assert_eq!(run(Some(vec![(late(true), ms(900))]), true), (false, 1));
}

#[test]
fn a_sitting_that_ends_or_runs_out_of_time_is_not_an_approval() {
    assert_eq!(run(Some(Vec::new()), true), (false, 1));
    let script = vec![
        (key("Tab"), ms(100)),
        (key("Enter"), Duration::from_secs(60)),
    ];
    assert_eq!(run(Some(script), true), (false, 1));
}

#[test]
fn no_surface_or_a_plan_key_that_is_not_pinned_is_not_an_approval_and_an_unpinned_key_is_never_shown()
 {
    assert_eq!(run(None, true), (false, 1));
    let script = vec![(key("Tab"), ms(100)), (key("Enter"), ms(900))];
    assert_eq!(run(Some(script), false), (false, 0));
}
