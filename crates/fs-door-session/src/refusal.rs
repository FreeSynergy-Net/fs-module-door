//! The one word of a caller without a session.
//!
//! Pattern: Null Object with no reason - unknown identity, wrong peer, wrong image, expired session, stale epoch, a switch that is
//! off or cannot be read and any error all give THIS value, so the answer never tells whether an identity or a word exists.

use std::fmt;

/// The word the caller hears.
pub const LOGIN_NEEDED: &str = "login-needed";

/// No session: log in first. It carries no reason and no source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoginNeeded;

impl fmt::Display for LoginNeeded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(LOGIN_NEEDED)
    }
}

impl std::error::Error for LoginNeeded {}
