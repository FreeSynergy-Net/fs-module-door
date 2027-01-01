//! The registered AI seats, read from one root-owned TOML file.
//!
//! Pattern: Repository (read-only) over a typed TOML file, read by the ONE trusted reader of the door (`read_trusted_toml`: the whole
//! way and the file judged by handle, no link followed, read once, bounded, `format` the first key, unknown fields refused). WRITING
//! the file is registering, widening or re-vouching a seat: human-only words with the door's one-shot confirmation, not here. A file
//! that does not read is refused as a whole, and the door then knows NO AI seat (fail closed).
//!
//! ```toml
//! format = "fs-seats/1"
//!
//! [[seat]]
//! name = "claude-reader"          # the seat name
//! uid = 1000                      # the user the program runs as
//! image = "/usr/bin/fs-starter"   # the canonical path of the installed program
//! voucher = "urn:uuid:..."        # the person who answers for the seat
//! actor = "urn:uuid:..."          # the ai-seat record the stamps name as caller (required; never the voucher, never shared)
//! words = ["workflow/list"]       # the command keys (module/word) of the seat, OR instead of `words`:
//! # profile = "seat.ai.reader"   # a name of the closed table (`profiles.rs`); both is refused, an unknown name refuses the file
//! ```

use std::path::{Path, PathBuf};

use fs_connection_local_contract::StampedWord;
use fs_connection_local_contract::names::ParticipantName;
use fs_core_os::PathFloor;
use fs_core_os::UserId;
use fs_core_value::{CheckedName as _, PartyKind, PersonRef, Reference};
use fs_door_signing::read_trusted_toml;
#[cfg(test)]
use fs_format_toml::parse_toml;
use serde::Deserialize;

use crate::seats::{AiSeat, AiSeats, SeatsFailure};

/// The longest seat file, in bytes.
pub const MAX_SEAT_FILE: u64 = 256 * 1024;
/// The most seats one file may hold.
pub const MAX_SEATS: usize = 1024;
/// The format key of the file.
pub const SEAT_FORMAT: &str = "fs-seats/1";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    #[allow(
        dead_code,
        reason = "the format key is checked by the reader before the fields are read"
    )]
    format: String,
    #[serde(default)]
    seat: Vec<RawSeat>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSeat {
    name: String,
    uid: u32,
    image: String,
    voucher: String,
    actor: String,
    #[serde(default)]
    words: Vec<String>,
    #[serde(default)]
    profile: Option<String>,
}

/// The seat file was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeatFileRefused {
    /// The 1-based seat (the n-th `[[seat]]`), `0` when the file as a whole was refused (not found, not trusted, unreadable, too long,
    /// wrong format, a field that does not fit).
    pub line: usize,
    /// What is wrong.
    pub reason: &'static str,
}

/// The AI seats of one parsed file.
#[derive(Clone, Debug, Default)]
pub struct SeatFile {
    seats: Vec<AiSeat>,
}

impl SeatFile {
    /// Reads the file of the installation: owned by root, on a way only root owns below `fs_core_os::SYSTEM_DATA` (the single anchor).
    ///
    /// # Errors
    /// [`SeatFileRefused`].
    pub fn load_system(path: &Path) -> Result<Self, SeatFileRefused> {
        Self::load(
            path,
            &PathFloor::System {
                anchors: vec![PathBuf::from(fs_core_os::SYSTEM_DATA)],
            },
        )
    }

    /// Reads the file through the one trusted reader.
    pub(crate) fn load(path: &Path, floor: &PathFloor) -> Result<Self, SeatFileRefused> {
        let raw: Raw = read_trusted_toml(path, floor, SEAT_FORMAT, MAX_SEAT_FILE).map_err(|e| {
            SeatFileRefused {
                line: 0,
                reason: e.reason,
            }
        })?;
        Self::from_raw(raw)
    }

    /// Reads text already in memory with the same rules (the rows of this crate).
    #[cfg(test)]
    // read by the file readers (Unix) and by the rows (Unix); a family without Unix users has neither
    #[cfg_attr(not(unix), allow(dead_code))]
    pub(crate) fn parse(text: &str) -> Result<Self, SeatFileRefused> {
        let raw: Raw = parse_toml(text, SEAT_FORMAT).map_err(|e| SeatFileRefused {
            line: 0,
            reason: e.reason,
        })?;
        Self::from_raw(raw)
    }

    fn from_raw(raw: Raw) -> Result<Self, SeatFileRefused> {
        let mut seats: Vec<AiSeat> = Vec::new();
        for (index, row) in raw.seat.into_iter().enumerate() {
            let bad = |reason| SeatFileRefused {
                line: index + 1,
                reason,
            };
            let name = ParticipantName::parse(&row.name)
                .map_err(|_| bad("the seat name is not a name"))?;
            if !row.image.starts_with('/')
                || row.image.contains("..")
                || row.image.bytes().any(|b| b.is_ascii_control())
            {
                return Err(bad("the program path is not an absolute canonical path"));
            }
            let voucher = Reference::parse(&row.voucher)
                .map_err(|_| bad("the voucher is not a reference"))?;
            let actor =
                Reference::parse(&row.actor).map_err(|_| bad("the actor is not a reference"))?;
            if actor == voucher {
                return Err(bad("the actor of a seat is never its voucher"));
            }
            let words = match row.profile.as_deref() {
                Some(_) if !row.words.is_empty() => {
                    return Err(bad("a seat names a profile or its own words, never both"));
                }
                Some(profile) => crate::profiles::words_of(profile)
                    .ok_or_else(|| bad("the profile is not in the closed table"))?,
                None if row.words.is_empty() => {
                    return Err(bad(
                        "a seat names a profile or its own words, never neither",
                    ));
                }
                None => row.words,
            };
            if words.iter().any(|w| !word_ok(w)) {
                return Err(bad(
                    "a granted word is empty or has a character outside a-z 0-9 . - _",
                ));
            }
            if seats.len() >= MAX_SEATS {
                return Err(bad("more seats than the file may hold"));
            }
            if seats.iter().any(|s| s.uid == row.uid && s.name == name) {
                return Err(bad("the seat of this user is defined twice"));
            }
            if seats.iter().any(|s| s.actor == actor) {
                return Err(bad("the actor is already bound to another seat"));
            }
            seats.push(AiSeat {
                name,
                actor,
                uid: row.uid,
                image_path: row.image,
                voucher: PersonRef {
                    id: voucher,
                    kind: PartyKind::Person,
                    frozen_copy: None,
                },
                words,
            });
        }
        Ok(Self { seats })
    }

    /// How many seats the file holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.seats.len()
    }

    /// Whether the file holds no seat.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.seats.is_empty()
    }
}

/// A seat word is the canonical key `module/word` and nothing else: both parts parsed, so a word-only or dotted key refuses the file.
fn word_ok(word: &str) -> bool {
    StampedWord::parse(word).is_some_and(|stamped| stamped.canonical() == word)
}

impl AiSeats for SeatFile {
    fn seat(&self, user: &UserId, name: &ParticipantName) -> Result<Option<AiSeat>, SeatsFailure> {
        Ok(self
            .seats
            .iter()
            .find(|s| s.is_user(user) && &s.name == name)
            .cloned())
    }

    fn vouched_by(&self, voucher: &PersonRef) -> Result<Vec<ParticipantName>, SeatsFailure> {
        Ok(self
            .seats
            .iter()
            .filter(|s| &s.voucher == voucher)
            .map(|s| s.name.clone())
            .collect())
    }
}
