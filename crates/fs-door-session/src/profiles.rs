//! The seat profiles: a CLOSED table of names that expand to the words a seat is granted.
//!
//! Pattern: Registry over closed data. A seat row of the seat file names a profile (`profile = "seat.ai.reader"`) OR lists its own
//! words, never both; a profile name that is not in this table refuses the WHOLE seat file (the door then knows no AI seat). The
//! words of a profile are a ceiling the guard chain and the host still judge: a word here is never a grant by itself.

/// One profile: its name and the words it grants.
struct Profile {
    name: &'static str,
    words: &'static [&'static str],
}

/// The closed table. A new profile is a new row here, with a row of the seat file tests.
const PROFILES: &[Profile] = &[
    Profile {
        name: "seat.ai.reader",
        words: &["workflow/list"],
    },
    Profile {
        name: "seat.ai.controller",
        words: &["workflow/list", "workflow/run"],
    },
];

/// The words of a profile, or `None` for a name that is not in the table.
pub(crate) fn words_of(name: &str) -> Option<Vec<String>> {
    PROFILES
        .iter()
        .find(|p| p.name == name)
        .map(|p| p.words.iter().map(|w| (*w).to_owned()).collect())
}
