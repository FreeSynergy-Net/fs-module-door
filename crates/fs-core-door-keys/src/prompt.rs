//! The consent prompt as a pure state machine: what a key does while the prompt is up.
//!
//! Pattern: State over the one key table. The focus starts on Deny. Enter activates the focused button. The Accept button arms only a
//! guard time after the prompt is fully drawn AND after the focus last moved onto it; a key that was already down when the prompt appeared, and any repeat, never answers. Escape
//! denies at once (denying is always safe). Every key that is not a key of the table does nothing here (the compositor holds it back).

use std::time::Duration;

use fs_object_shortcut::{Platform, Shortcut};

use crate::table::{Action, ReservedKeys};

/// The two buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    /// The Deny button (the focus starts here).
    Deny,
    /// The Accept button.
    Accept,
}

/// One key press as the compositor sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyPress<'a> {
    /// The key as a shortcut of the one notation.
    pub key: &'a Shortcut,
    /// Whether this is a repeat of a held key.
    pub repeat: bool,
    /// Whether the key was already down before the prompt was fully drawn.
    pub down_before_drawn: bool,
}

/// What the press did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing (a key that is not the prompt's, a press too early, a repeat).
    Nothing,
    /// The focus moved.
    Moved(Focus),
    /// The person accepted: the ONLY way to this outcome.
    Accepted,
    /// The person denied.
    Denied,
}

/// The prompt, from the moment it is fully drawn.
#[derive(Debug)]
pub struct Prompt<'t> {
    table: &'t ReservedKeys,
    platform: Platform,
    /// When the guard time of the Accept button started: the moment the prompt was drawn, or the last moment the focus moved onto Accept.
    guard_from: Duration,
    focus: Focus,
}

impl<'t> Prompt<'t> {
    /// A prompt fully drawn at `drawn_at` (the host's monotonic reading); the focus is on Deny.
    #[must_use]
    pub const fn drawn(table: &'t ReservedKeys, platform: Platform, drawn_at: Duration) -> Self {
        Self {
            table,
            platform,
            guard_from: drawn_at,
            focus: Focus::Deny,
        }
    }

    /// The focused button.
    #[must_use]
    pub const fn focus(&self) -> Focus {
        self.focus
    }

    fn armed(&self, now: Duration) -> bool {
        now.saturating_sub(self.guard_from) >= self.table.arm_after()
    }

    /// A pointer press on a button at `now`, with the same guard as the keys: the Accept button answers only when armed and when the press
    /// did not start before the prompt was drawn; the Deny button always denies (denying is always safe).
    pub fn pointer(&mut self, button: Focus, started_before_drawn: bool, now: Duration) -> Outcome {
        match button {
            Focus::Deny => Outcome::Denied,
            Focus::Accept if self.armed(now) && !started_before_drawn => Outcome::Accepted,
            Focus::Accept => Outcome::Nothing,
        }
    }

    /// One key press at `now`.
    pub fn press(&mut self, press: &KeyPress<'_>, now: Duration) -> Outcome {
        let Some(action) = self.table.prompt_action(press.key, self.platform) else {
            return Outcome::Nothing;
        };
        match action {
            Action::Deny => Outcome::Denied,
            Action::FocusNext | Action::FocusPrevious => {
                // two buttons: next and previous both go to the other one
                self.focus = match self.focus {
                    Focus::Deny => {
                        // the guard starts again every time Accept gets the focus: Tab then Enter cannot accept at once
                        self.guard_from = now;
                        Focus::Accept
                    }
                    Focus::Accept => Focus::Deny,
                };
                Outcome::Moved(self.focus)
            }
            Action::ActivateFocused => {
                // Enter that comes too early, is held or repeats does nothing on EITHER button: someone typing Enter as the prompt
                // appears must not lose the request (Escape stays the immediate deny)
                if !self.armed(now) || press.repeat || press.down_before_drawn {
                    return Outcome::Nothing;
                }
                match self.focus {
                    Focus::Deny => Outcome::Denied,
                    Focus::Accept => Outcome::Accepted,
                }
            }
        }
    }
}
