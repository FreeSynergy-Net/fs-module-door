//! Rows of the one key table: the table reads in the one notation of the shortcut crate, the Meta modifier reserves every combination
//! on Linux and Windows but on macOS only the listed Cmd chords (so `Primary+S` stays free there), a table that is smaller or
//! malformed is refused as a whole, and the prompt keys answer.
//!
//! Pattern: Test rows over the built-in table and over made-up texts.

use std::sync::LazyLock;
use std::time::Duration;

use fs_core_door_keys::{Action, Focus, KeyPress, Outcome, Prompt, ReservedKeys};
use fs_object_shortcut::{Platform, Shortcut};

const LINUX: Platform = Platform::Linux;
const WINDOWS: Platform = Platform::Windows;
const APPLE: Platform = Platform::Apple;

fn key(text: &str) -> Shortcut {
    Shortcut::parse(text).unwrap()
}

static ENTER: LazyLock<Shortcut> = LazyLock::new(|| key("Enter"));
static ESCAPE: LazyLock<Shortcut> = LazyLock::new(|| key("Escape"));
static TAB: LazyLock<Shortcut> = LazyLock::new(|| key("Tab"));
static SHIFT_TAB: LazyLock<Shortcut> = LazyLock::new(|| key("Shift+Tab"));
static CONTROL_S: LazyLock<Shortcut> = LazyLock::new(|| key("Control+S"));
static SPACE: LazyLock<Shortcut> = LazyLock::new(|| key("Space"));

#[test]
fn the_builtin_table_reads_and_keeps_the_chords_of_the_operating_system_on_every_platform() {
    let table = ReservedKeys::builtin();
    for platform in [LINUX, WINDOWS, APPLE] {
        for text in [
            "Control+Alt+Delete",
            "Control+Alt+Backspace",
            "Control+Alt+Escape",
        ] {
            assert!(
                table.is_reserved(&key(text), platform),
                "{text} on {platform:?}"
            );
        }
    }
    assert_eq!(table.reserved_modifiers(LINUX).count(), 1);
    assert_eq!(table.reserved_modifiers(WINDOWS).count(), 1);
    assert_eq!(table.reserved_modifiers(APPLE).count(), 0);
}

#[test]
fn on_linux_and_windows_every_combination_with_meta_is_reserved_and_an_ordinary_shortcut_is_not() {
    let table = ReservedKeys::builtin();
    for platform in [LINUX, WINDOWS] {
        for text in [
            "Meta+L",
            "Control+Meta+T",
            "Control+Alt+Shift+Meta+X",
            "Meta+ArrowLeft",
        ] {
            assert!(table.is_reserved(&key(text), platform), "{text}");
        }
        for text in [
            "Control+S",
            "Alt+F4",
            "Control+Shift+A",
            "ArrowLeft",
            "Primary+S",
        ] {
            assert!(!table.is_reserved(&key(text), platform), "{text}");
        }
    }
}

#[test]
fn on_apple_primary_s_is_free_and_only_the_listed_cmd_chords_are_reserved() {
    let table = ReservedKeys::builtin();
    // `Primary` is Cmd there: a whole-Meta reservation would take every Primary shortcut of every program
    for text in ["Primary+S", "Meta+S", "Primary+Shift+A", "Control+S"] {
        assert!(!table.is_reserved(&key(text), APPLE), "{text}");
    }
    for text in ["Meta+Q", "Primary+Q", "Meta+Space", "Meta+Tab"] {
        assert!(table.is_reserved(&key(text), APPLE), "{text}");
    }
    // the same chord is a plain shortcut on Linux: Primary+Q is Control+Q there
    assert!(!table.is_reserved(&key("Primary+Q"), LINUX));
}

#[test]
fn the_prompt_keys_have_their_actions_and_everything_else_is_held_back() {
    let table = ReservedKeys::builtin();
    let action = |text: &str| table.prompt_action(&key(text), LINUX);
    assert_eq!(action("Enter"), Some(Action::ActivateFocused));
    assert_eq!(action("Escape"), Some(Action::Deny));
    assert_eq!(action("Tab"), Some(Action::FocusNext));
    assert_eq!(action("Shift+Tab"), Some(Action::FocusPrevious));
    assert_eq!(action("ArrowLeft"), Some(Action::FocusPrevious));
    assert_eq!(action("ArrowRight"), Some(Action::FocusNext));
    assert_eq!(action("Space"), None);
    assert!(table.is_reserved_while_prompt(&key("Control+S"), LINUX));
    assert_eq!(table.arm_after(), Duration::from_millis(750));
}

fn press(shortcut: &Shortcut) -> KeyPress<'_> {
    KeyPress {
        key: shortcut,
        repeat: false,
        down_before_drawn: false,
    }
}

fn at(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

#[test]
fn enter_that_comes_too_early_is_held_or_repeats_does_nothing_on_either_button() {
    let mut prompt = Prompt::drawn(ReservedKeys::builtin(), LINUX, at(1000));
    assert_eq!(prompt.focus(), Focus::Deny);
    assert_eq!(
        prompt.press(&press(&ENTER), at(1010)),
        Outcome::Nothing,
        "early on Deny"
    );
    let repeat = KeyPress {
        repeat: true,
        ..press(&ENTER)
    };
    assert_eq!(
        prompt.press(&repeat, at(3000)),
        Outcome::Nothing,
        "a repeat on Deny"
    );
    let held = KeyPress {
        down_before_drawn: true,
        ..press(&ENTER)
    };
    assert_eq!(
        prompt.press(&held, at(3000)),
        Outcome::Nothing,
        "a held key on Deny"
    );
    assert_eq!(
        prompt.press(&press(&ENTER), at(3000)),
        Outcome::Denied,
        "a deliberate Enter on Deny denies once armed"
    );
    assert_eq!(
        prompt.press(&press(&ESCAPE), at(1011)),
        Outcome::Denied,
        "Escape denies at once"
    );
}

#[test]
fn a_pointer_press_has_the_same_guard_and_deny_always_works() {
    let mut prompt = Prompt::drawn(ReservedKeys::builtin(), LINUX, at(1000));
    assert_eq!(
        prompt.pointer(Focus::Accept, false, at(1100)),
        Outcome::Nothing,
        "too early"
    );
    assert_eq!(
        prompt.pointer(Focus::Accept, true, at(3000)),
        Outcome::Nothing,
        "the press began before the prompt was drawn"
    );
    assert_eq!(
        prompt.pointer(Focus::Accept, false, at(1750)),
        Outcome::Accepted
    );
    assert_eq!(prompt.pointer(Focus::Deny, true, at(1001)), Outcome::Denied);
}

#[test]
fn tab_then_enter_accepts_only_after_the_guard_time_and_never_on_a_repeat_or_a_held_key() {
    let table = ReservedKeys::builtin();
    let mut prompt = Prompt::drawn(table, LINUX, at(1000));
    assert_eq!(
        prompt.press(&press(&TAB), at(1100)),
        Outcome::Moved(Focus::Accept)
    );
    assert_eq!(
        prompt.press(&press(&ENTER), at(1200)),
        Outcome::Nothing,
        "too early"
    );
    let repeat = KeyPress {
        repeat: true,
        ..press(&ENTER)
    };
    assert_eq!(
        prompt.press(&repeat, at(2000)),
        Outcome::Nothing,
        "a repeat never answers"
    );
    let held = KeyPress {
        down_before_drawn: true,
        ..press(&ENTER)
    };
    assert_eq!(
        prompt.press(&held, at(2000)),
        Outcome::Nothing,
        "a key already down never answers"
    );
    assert_eq!(
        prompt.press(&press(&ENTER), at(1849)),
        Outcome::Nothing,
        "one millisecond short of the guard from the moment Accept got the focus"
    );
    assert_eq!(prompt.press(&press(&ENTER), at(1850)), Outcome::Accepted);
}

#[test]
fn escape_denies_at_once_and_a_key_that_is_not_the_prompts_does_nothing() {
    let mut prompt = Prompt::drawn(ReservedKeys::builtin(), LINUX, at(0));
    assert_eq!(
        prompt.press(&press(&TAB), at(10)),
        Outcome::Moved(Focus::Accept)
    );
    assert_eq!(prompt.press(&press(&ESCAPE), at(11)), Outcome::Denied);
    assert_eq!(prompt.press(&press(&CONTROL_S), at(12)), Outcome::Nothing);
    assert_eq!(prompt.press(&press(&SPACE), at(13)), Outcome::Nothing);
}

#[test]
fn a_table_that_is_malformed_or_smaller_than_the_rules_is_refused_as_a_whole() {
    let full = include_str!("../data/reserved-keys.toml");
    assert!(ReservedKeys::read(full).is_ok());
    for (text, why) in [
        (
            full.replace("fs-reserved-keys/2", "other/1"),
            "another format",
        ),
        (
            full.replace("Control+Alt+Delete", "Control+Alt+Zork"),
            "a chord that is not a shortcut",
        ),
        (
            full.replace("name = \"Meta\"", "name = \"Hyper\""),
            "an unknown modifier",
        ),
        (
            full.replace("\"linux\", \"windows\"", "\"linux\", \"plan9\""),
            "an unknown platform",
        ),
        (full.replace("focus-next", "maybe"), "an unknown action"),
        (
            full.replace("arm_after_ms = 750", "arm_after_ms = 10"),
            "a guard time that is too short",
        ),
        (format!("{full}\nextra = 1\n"), "an unknown key"),
        (
            "format = \"fs-reserved-keys/2\"\n".to_owned(),
            "an empty table",
        ),
    ] {
        assert!(ReservedKeys::read(&text).is_err(), "{why}");
    }
}

#[test]
fn the_guard_starts_again_every_time_accept_gets_the_focus() {
    let mut prompt = Prompt::drawn(ReservedKeys::builtin(), LINUX, at(0));
    // long after the prompt was drawn, Tab then an immediate Enter must not accept
    assert_eq!(
        prompt.press(&press(&TAB), at(10_000)),
        Outcome::Moved(Focus::Accept)
    );
    assert_eq!(prompt.press(&press(&ENTER), at(10_001)), Outcome::Nothing);
    assert_eq!(prompt.press(&press(&ENTER), at(10_750)), Outcome::Accepted);
    // leave and come back: the guard starts again
    assert_eq!(
        prompt.press(&press(&SHIFT_TAB), at(11_000)),
        Outcome::Moved(Focus::Deny)
    );
    assert_eq!(
        prompt.press(&press(&TAB), at(11_001)),
        Outcome::Moved(Focus::Accept)
    );
    assert_eq!(prompt.press(&press(&ENTER), at(11_002)), Outcome::Nothing);
}
