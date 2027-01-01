//! The kind of an operator: code, named by a dotted word.
//!
//! Pattern: Value Object under a Layer Supertype (`CheckedName`) - a kind is code (a signed crate); an operator is an object made from a kind.

use std::borrow::Cow;
use std::fmt;

use fs_core_value::CheckedName;
use fs_core_value::ValueProblem;

/// The longest dotted kind word, in bytes.
pub const OPERATOR_KIND_MAX: usize = 64;

/// Dotted lower-case word: parts of letters, digits and single `-`, each starting with a letter, joined by `.`.
const fn dotted(text: &str) -> Result<(), ValueProblem> {
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        return Err(ValueProblem::Empty);
    }
    if bytes.len() > OPERATOR_KIND_MAX {
        return Err(ValueProblem::TooLong);
    }
    let mut at = 0;
    let (mut part_starts, mut after_hyphen) = (true, false);
    while at < bytes.len() {
        match bytes[at] {
            b'a'..=b'z' => (part_starts, after_hyphen) = (false, false),
            b'0'..=b'9' if !part_starts => after_hyphen = false,
            b'-' if !part_starts && !after_hyphen => after_hyphen = true,
            b'.' if !part_starts && !after_hyphen => part_starts = true,
            _ => return Err(ValueProblem::Character),
        }
        at += 1;
    }
    if part_starts || after_hyphen {
        return Err(ValueProblem::Character);
    }
    Ok(())
}

/// Pattern: Value Object - the kind of an operator (`guard.actors`, `guard.group`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct OperatorKind(Cow<'static, str>);

impl OperatorKind {
    /// The constant `word`, for `const` items: there a bad form does not compile.
    ///
    /// # Panics
    /// `word` does not have the form; in a `const` item that is a compile error.
    #[must_use]
    pub const fn fixed(word: &'static str) -> Self {
        assert!(dotted(word).is_ok(), "not a dotted lower-case word");
        Self(Cow::Borrowed(word))
    }
}

impl CheckedName for OperatorKind {
    fn parse(text: &str) -> Result<Self, ValueProblem> {
        dotted(text)?;
        Ok(Self(Cow::Owned(text.to_owned())))
    }

    fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for OperatorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
