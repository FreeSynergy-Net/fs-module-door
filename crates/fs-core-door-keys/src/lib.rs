//! The ONE table of the keys the trusted layer and the consent prompt keep.
//!
//! Pattern: Registry as data (the table is `data/reserved-keys.toml`, read once through the one TOML reader, checked, then held as a
//! value) behind a read-only Facade. The compositor and every other consumer READ this table; there is no second copy and no way to
//! remove a key: a consumer may only add keys of its own on top (settings add, never remove). Everything is fail closed: a table that
//! does not read, a key that is not a shortcut, or a modifier or platform that is not known refuses the table as a whole (the build of the
//! crate's own rows fails), never a smaller table.
//!
//! The notation is the ONE notation of `fs-object-shortcut` (`Control+Alt+Delete`, `Shift+Tab`, `ArrowLeft`, `Primary+S`); this crate has
//! no spelling of its own. Comparison is done on a platform: `Primary` is Control on Linux and Windows and Meta (Cmd) on macOS.
//!
//! Rules the table carries: (1) a chord is reserved on the platforms it names; (2) every key combination with a reserved modifier is
//! reserved on the platforms that modifier names (Meta on Linux and Windows; on macOS only the listed Cmd chords, since `Primary` is Cmd there);
//! (3) while a consent prompt is up, the keys of the prompt are the prompt's and EVERY other shortcut is reserved too, so nothing can answer
//! the prompt or race it; (4) Enter activates the FOCUSED button (the focus starts on Deny), the Accept button arms only a guard time after
//! the prompt is fully drawn, a key already down or a repeat never answers, and Escape denies at once ([`Prompt`]).

#![deny(missing_docs)]
#![warn(clippy::pedantic)]

mod prompt;
mod table;

pub use prompt::{Focus, KeyPress, Outcome, Prompt};
pub use table::{Action, FORMAT, GUARD_BOUNDS_MS, ReservedKeys, TableRefused};
