//! The person approves a plan on the trusted surface of the compositor, through the one consent prompt of the door.
//!
//! Pattern: Adapter of the port [`Approval`] over the state machine [`Prompt`] of `fs-core-door-keys`, and a Port of its own
//! ([`TrustedSurface`]) for the thing the door does not own: drawing. The surface is the compositor's trusted layer (never a client
//! window); this file only reads what it reports. Fail closed: no surface, a plan key that is not pinned, a sitting that ends, a time
//! that runs out, or anything but the Accept answer of the prompt is "not approved". The prompt is shown ONLY when the helper would
//! accept the signature afterwards ([`PinCheck`]): a person never approves a plan the helper must refuse.

use std::time::Duration;

use fs_core_door_keys::{Focus, KeyPress, Outcome, Prompt, ReservedKeys};
use fs_core_door_service::{Approval, PlanView};
use fs_core_os::PlanId;
use fs_core_value::Reference;
use fs_object_shortcut::{Platform, Shortcut};

/// What the trusted surface reports of the person, in the order it happens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    /// A key press (the key as a shortcut of the one notation; a key that is no shortcut is not reported as a key).
    Key {
        /// The key.
        key: Shortcut,
        /// Whether this is a repeat of a held key.
        repeat: bool,
        /// Whether the key was already down before the prompt was fully drawn.
        down_before_drawn: bool,
    },
    /// A pointer press on a button.
    Pointer {
        /// The button.
        button: Focus,
        /// Whether the press began before the prompt was fully drawn.
        started_before_drawn: bool,
    },
}

/// One sitting of the prompt on the surface: it is drawn, and it reports input until it closes.
pub trait Sitting {
    /// The monotonic reading at which the prompt was FULLY drawn.
    fn drawn_at(&self) -> Duration;

    /// The next input and the monotonic reading it happened at; `None` when the sitting ended (closed, or `until` passed).
    fn next(&mut self, until: Duration) -> Option<(Input, Duration)>;
}

/// The trusted surface that draws what the door says, never what a client says.
pub trait TrustedSurface: Send + Sync {
    /// The sitting.
    type Sitting: Sitting;

    /// Draws `person`, the plan id and the typed view; `None` when there is no trusted surface to draw on.
    fn show(&self, person: &Reference, id: &PlanId, view: &PlanView) -> Option<Self::Sitting>;
}

/// Whether the key that will sign is the key the helper trusts for plans.
pub trait PinCheck: Send + Sync {
    /// True only when the door's plan key is pinned with the role `plan` in the trusted-keys file the helper reads.
    fn plan_key_is_pinned(&self) -> bool;
}

/// The approval of the signing word over a trusted surface.
pub struct PromptApproval<S, P> {
    surface: S,
    pinned: P,
    table: &'static ReservedKeys,
    platform: Platform,
    wait: Duration,
}

impl<S, P> PromptApproval<S, P> {
    /// An approval that waits at most `wait` after the prompt is drawn; the keys are those of the built-in table, read for `platform`.
    #[must_use]
    pub fn new(surface: S, pinned: P, platform: Platform, wait: Duration) -> Self {
        Self {
            surface,
            pinned,
            table: ReservedKeys::builtin(),
            platform,
            wait,
        }
    }
}

impl<S: TrustedSurface, P: PinCheck> Approval for PromptApproval<S, P> {
    fn approves(&self, person: &Reference, id: &PlanId, view: &PlanView) -> bool {
        if !self.pinned.plan_key_is_pinned() {
            return false;
        }
        let Some(mut sitting) = self.surface.show(person, id, view) else {
            return false;
        };
        let drawn = sitting.drawn_at();
        let until = drawn.saturating_add(self.wait);
        let mut prompt = Prompt::drawn(self.table, self.platform, drawn);
        while let Some((input, now)) = sitting.next(until) {
            if now > until {
                return false;
            }
            let outcome = match input {
                Input::Key {
                    key,
                    repeat,
                    down_before_drawn,
                } => prompt.press(
                    &KeyPress {
                        key: &key,
                        repeat,
                        down_before_drawn,
                    },
                    now,
                ),
                Input::Pointer {
                    button,
                    started_before_drawn,
                } => prompt.pointer(button, started_before_drawn, now),
            };
            match outcome {
                Outcome::Accepted => return true,
                Outcome::Denied => return false,
                Outcome::Nothing | Outcome::Moved(_) => {}
            }
        }
        false
    }
}
