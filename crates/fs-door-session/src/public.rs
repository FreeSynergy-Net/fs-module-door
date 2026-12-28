//! The words that answer without a session.
//!
//! Pattern: Registry as data (`data/public-words.txt`, read once). A word is public only when BOTH say so: the audience of the
//! command in the sheet (the module's data, default not public) AND this allow list (the door's data). A module can therefore never
//! make its own word public, and a public word never lists modules or other words.

use std::collections::BTreeSet;
use std::sync::OnceLock;

const DATA: &str = include_str!("../data/public-words.txt");

/// A word declared public by its sheet is not on the allow list: the check refuses it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicRefused {
    /// The word.
    pub word: String,
}

/// The allow list of public words.
#[derive(Debug)]
pub struct PublicWords {
    words: BTreeSet<String>,
}

impl PublicWords {
    /// The list of this crate, read once.
    #[must_use]
    pub fn standard() -> &'static PublicWords {
        static LIST: OnceLock<PublicWords> = OnceLock::new();
        LIST.get_or_init(|| Self::parse(DATA))
    }

    /// One word per line; blank lines and `#` lines are skipped; a line with a space is not a word and is skipped.
    pub(crate) fn parse(text: &str) -> Self {
        let words = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.contains(' '))
            .map(str::to_owned)
            .collect();
        Self { words }
    }

    /// The check of a command at load: a word that its sheet declares public must be on the list.
    ///
    /// # Errors
    /// [`PublicRefused`] when `declared_public` is true and the word is not on the list.
    pub fn check_declared(&self, word: &str, declared_public: bool) -> Result<(), PublicRefused> {
        if declared_public && !self.words.contains(word) {
            return Err(PublicRefused {
                word: word.to_owned(),
            });
        }
        Ok(())
    }

    /// Whether a word answers without a session: declared public by its sheet AND on the list.
    #[must_use]
    pub fn answers_without_session(&self, word: &str, declared_public: bool) -> bool {
        declared_public && self.words.contains(word)
    }
}
