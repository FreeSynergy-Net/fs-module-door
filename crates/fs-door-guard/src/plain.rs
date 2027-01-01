//! The one form of the small names of the door.
//!
//! Pattern: Specification - parse, don't validate; the names are built once at the edge from this form.

use fs_core_value::ValueProblem;

/// Lower-case ASCII letters, digits and the given separators; first and last a letter or digit; no doubled separator.
///
/// # Errors
/// [`ValueProblem`]: empty, too long or a character that is not of the form.
pub fn plain(text: &str, max: usize, separators: &[u8]) -> Result<(), ValueProblem> {
    let (Some(first), Some(last)) = (text.bytes().next(), text.bytes().next_back()) else {
        return Err(ValueProblem::Empty);
    };
    if text.len() > max {
        return Err(ValueProblem::TooLong);
    }
    let word = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    let formed = word(first)
        && word(last)
        && text.bytes().all(|b| word(b) || separators.contains(&b))
        && !text
            .as_bytes()
            .windows(2)
            .any(|w| !word(w[0]) && !word(w[1]));
    if formed {
        Ok(())
    } else {
        Err(ValueProblem::Character)
    }
}
