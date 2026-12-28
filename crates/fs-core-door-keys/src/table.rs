//! The table of the reserved keys: the data file read once, checked, and held as a read-only value.
//!
//! Pattern: Registry as data (see the crate header). Every key is a [`Shortcut`] of the one notation of `fs-object-shortcut`; this
//! crate has no spelling of its own.

use std::sync::OnceLock;
use std::time::Duration;

use fs_core_format_toml::parse_toml;
use fs_object_shortcut::{Modifiers, Platform, Shortcut};
use serde::Deserialize;

/// The format key of the table file.
pub const FORMAT: &str = "fs-reserved-keys/2";

const TABLE: &str = include_str!("../data/reserved-keys.toml");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    #[allow(dead_code, reason = "the format key is checked by the reader")]
    format: String,
    chord: Vec<RawChord>,
    prompt: Vec<RawPrompt>,
    guard: RawGuard,
    modifier: Vec<RawModifier>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGuard {
    arm_after_ms: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawChord {
    key: String,
    platforms: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPrompt {
    key: String,
    action: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawModifier {
    name: String,
    platforms: Vec<String>,
}

/// What a key of the consent prompt does.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Activates the focused button (accept only when it is the armed Accept button).
    ActivateFocused,
    /// Denies at once.
    Deny,
    /// Moves the focus to the next button.
    FocusNext,
    /// Moves the focus to the previous button.
    FocusPrevious,
}

/// The shortest and the longest guard time the table may name.
pub const GUARD_BOUNDS_MS: std::ops::RangeInclusive<u64> = 300..=5000;

/// The table could not be read or does not hold the rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableRefused {
    /// What is wrong, in plain words.
    pub reason: &'static str,
}

/// The platforms a line holds on (`None` in the file: all of them).
type Where = Vec<Platform>;

/// The keys the trusted layer keeps. Read-only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReservedKeys {
    chords: Vec<(Shortcut, Where)>,
    prompt: Vec<(Shortcut, Action)>,
    arm_after: Duration,
    modifiers: Vec<(Modifiers, Where)>,
}

const ALL: [Platform; 3] = [Platform::Linux, Platform::Windows, Platform::Apple];

fn platforms(names: Option<Vec<String>>) -> Result<Where, TableRefused> {
    let Some(names) = names else {
        return Ok(ALL.to_vec());
    };
    if names.is_empty() {
        return Err(TableRefused {
            reason: "a line names no platform",
        });
    }
    names
        .iter()
        .map(|name| match name.as_str() {
            "linux" => Ok(Platform::Linux),
            "windows" => Ok(Platform::Windows),
            "apple" => Ok(Platform::Apple),
            _ => Err(TableRefused {
                reason: "an unknown platform",
            }),
        })
        .collect()
}

/// A modifier of the table: one of the four that name a physical key (`Primary` is a spelling of Control or Meta, never reserved by name).
fn one_modifier(name: &str) -> Result<Modifiers, TableRefused> {
    let mut modifiers = Modifiers::default();
    match name {
        "Control" => modifiers.control = true,
        "Alt" => modifiers.alt = true,
        "Shift" => modifiers.shift = true,
        "Meta" => modifiers.meta = true,
        _ => {
            return Err(TableRefused {
                reason: "an unknown modifier",
            });
        }
    }
    Ok(modifiers)
}

fn has(held: Modifiers, wanted: Modifiers) -> bool {
    (!wanted.control || held.control)
        && (!wanted.alt || held.alt)
        && (!wanted.shift || held.shift)
        && (!wanted.meta || held.meta)
}

impl ReservedKeys {
    /// The table of this build, read once and checked.
    ///
    /// # Panics
    /// Never for a build whose rows pass: the table is part of the crate and the rows read it.
    #[must_use]
    pub fn builtin() -> &'static Self {
        static TABLE_ONCE: OnceLock<ReservedKeys> = OnceLock::new();
        TABLE_ONCE.get_or_init(|| Self::read(TABLE).expect("the table of the crate reads"))
    }

    /// Reads a table text.
    ///
    /// # Errors
    /// [`TableRefused`] for text that does not read, a key that is not a shortcut of the one notation, an unknown platform, modifier or
    /// answer, or an empty part (a table with no chord, no prompt key or no modifier is refused: it would silently keep nothing).
    pub fn read(text: &str) -> Result<Self, TableRefused> {
        let refuse = |reason| TableRefused { reason };
        let raw: Raw = parse_toml(text, FORMAT).map_err(|e| refuse(e.reason))?;
        if raw.chord.is_empty() || raw.prompt.is_empty() || raw.modifier.is_empty() {
            return Err(refuse("a part of the table is empty"));
        }
        let mut modifiers = Vec::new();
        for m in raw.modifier {
            modifiers.push((one_modifier(&m.name)?, platforms(Some(m.platforms))?));
        }
        let mut chords = Vec::new();
        for c in raw.chord {
            let shortcut =
                Shortcut::parse(&c.key).map_err(|_| refuse("a chord is not a shortcut"))?;
            chords.push((shortcut, platforms(c.platforms)?));
        }
        let mut prompt = Vec::new();
        for p in raw.prompt {
            let shortcut =
                Shortcut::parse(&p.key).map_err(|_| refuse("a prompt key is not a shortcut"))?;
            let action = match p.action.as_str() {
                "activate-focused" => Action::ActivateFocused,
                "deny" => Action::Deny,
                "focus-next" => Action::FocusNext,
                "focus-previous" => Action::FocusPrevious,
                _ => return Err(refuse("an unknown action")),
            };
            prompt.push((shortcut, action));
        }
        if !GUARD_BOUNDS_MS.contains(&raw.guard.arm_after_ms) {
            return Err(refuse("the guard time is outside its bounds"));
        }
        Ok(Self {
            chords,
            prompt,
            arm_after: Duration::from_millis(raw.guard.arm_after_ms),
            modifiers,
        })
    }

    /// The chords the trusted layer keeps on `platform`.
    pub fn chords(&self, platform: Platform) -> impl Iterator<Item = &Shortcut> {
        self.chords
            .iter()
            .filter(move |(_, on)| on.contains(&platform))
            .map(|(shortcut, _)| shortcut)
    }

    /// The modifiers whose every combination is reserved on `platform` (each as a value with that one key set).
    pub fn reserved_modifiers(&self, platform: Platform) -> impl Iterator<Item = Modifiers> + '_ {
        self.modifiers
            .iter()
            .filter(move |(_, on)| on.contains(&platform))
            .map(|(modifiers, _)| *modifiers)
    }

    /// How long after the prompt is fully drawn the Accept button arms.
    #[must_use]
    pub const fn arm_after(&self) -> Duration {
        self.arm_after
    }

    /// What the key does while a consent prompt is up; `None` for a key that is not a key of the prompt.
    #[must_use]
    pub fn prompt_action(&self, key: &Shortcut, platform: Platform) -> Option<Action> {
        self.prompt
            .iter()
            .find(|(own, _)| own.same_as(key, platform))
            .map(|(_, action)| *action)
    }

    /// Whether `key` is reserved on `platform` when NO prompt is up: a chord of the table that holds there, or a combination that has a
    /// modifier reserved there (`Primary` is resolved first, so on macOS `Primary+S` is Cmd+S and is free while Cmd+Q is listed).
    #[must_use]
    pub fn is_reserved(&self, key: &Shortcut, platform: Platform) -> bool {
        if self
            .chords(platform)
            .any(|chord| chord.same_as(key, platform))
        {
            return true;
        }
        let held = key.modifiers().resolved(platform);
        self.reserved_modifiers(platform)
            .any(|reserved| has(held, reserved))
    }

    /// Whether `key` is reserved WHILE a consent prompt is up: everything is (the prompt's own keys answer the prompt, every other
    /// shortcut is held back).
    #[must_use]
    pub const fn is_reserved_while_prompt(&self, _key: &Shortcut, _platform: Platform) -> bool {
        true
    }
}
