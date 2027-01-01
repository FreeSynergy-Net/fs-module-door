//! The real seat records: one root-owned TOML file, read by the one trusted reader of the door.
//!
//! Pattern: Repository (read-only) over a typed file; `read_trusted_toml` judges the whole way and the file by handle (no link
//! followed), reads once under a bound, wants `format` as the first key and refuses unknown fields. WRITING the file grants a stamp
//! identity: a human-only word of its own with the door's one-shot confirmation, not here. A file that does not read is refused as a
//! whole and the door then knows NO seat (fail closed).
//!
//! ```toml
//! format = "fs-seat-records/1"
//!
//! [[record]]
//! acting = "ai"                    # person, ai or machine (a run is never a record)
//! uid = 1000                       # the user the program runs as
//! image = "/usr/bin/fs-agent"      # the canonical path of the installed program
//! caller = "urn:uuid:..."          # the reference the stamps carry as caller
//! seat = "claude-reader"           # optional: the seat name
//! home = "urn:uuid:..."            # optional
//! principal = "urn:uuid:..."       # a person: none; an ai or a machine: the person it answers to
//! audiences = ["fs-workflow"]      # the hosts it may ask a stamp for (default none)
//! person_input = false             # true only for a person seat whose program takes a person's real input
//! ```

use fs_core_os::UserId;
use std::path::{Path, PathBuf};

use fs_connection_local_contract::Acting;
use fs_connection_local_contract::names::{HostName, ParticipantName};
use fs_core_os::PathFloor;
use fs_core_value::{CheckedName as _, PartyKind, PersonRef, Reference};
use fs_door_signing::read_trusted_toml;
use fs_format_toml::TomlRefused;
#[cfg(test)]
use fs_format_toml::parse_toml;
use serde::Deserialize;
use sha2::Digest as _;

use crate::{ImageId, RecordsError, SeatClasses, SeatRecord, SeatRecords};

/// The longest record file, in bytes.
pub const MAX_RECORD_FILE: u64 = 256 * 1024;
/// The most records one file may hold.
pub const MAX_RECORDS: usize = 1024;
/// The format key of the file.
pub const RECORD_FORMAT: &str = "fs-seat-records/1";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    #[allow(
        dead_code,
        reason = "the format key is checked by the reader before the fields are read"
    )]
    format: String,
    #[serde(default)]
    record: Vec<RawRecord>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRecord {
    acting: String,
    uid: u32,
    image: String,
    caller: String,
    seat: Option<String>,
    home: Option<String>,
    principal: Option<String>,
    #[serde(default)]
    audiences: Vec<String>,
    #[serde(default)]
    person_input: bool,
}

/// The record file was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordFileRefused {
    /// The 1-based record (the n-th `[[record]]`), `0` when the file as a whole was refused (not found, not trusted, unreadable, too
    /// long, wrong format, a field that does not fit).
    pub line: usize,
    /// What is wrong.
    pub reason: &'static str,
}

/// The seat records of one parsed file.
#[derive(Clone, Debug, Default)]
pub struct RecordFile {
    rows: Vec<(SeatRecord, bool)>,
    digest: [u8; 32],
}

impl RecordFile {
    /// Reads the file of the installation: owned by root, on a way only root owns below `fs_core_os::SYSTEM_DATA` (the single anchor).
    ///
    /// # Errors
    /// [`RecordFileRefused`].
    pub fn load_system(path: &Path) -> Result<Self, RecordFileRefused> {
        let floor = PathFloor::System {
            anchors: vec![PathBuf::from(fs_core_os::SYSTEM_DATA)],
        };
        Self::load(path, &floor)
    }

    pub(crate) fn load(path: &Path, floor: &PathFloor) -> Result<Self, RecordFileRefused> {
        let whole = |e: TomlRefused| RecordFileRefused {
            line: 0,
            reason: e.reason,
        };
        // the digest is of the bytes the reader judged, so the file is read ONCE, as text, and parsed from that text
        let raw: Raw =
            read_trusted_toml(path, floor, RECORD_FORMAT, MAX_RECORD_FILE).map_err(whole)?;
        let digest = digest_of(&raw);
        Self::from_raw(raw, digest)
    }

    /// Reads text already in memory with the same rules (the rows of this crate).
    #[cfg(test)]
    pub(crate) fn parse(text: &str) -> Result<Self, RecordFileRefused> {
        let raw: Raw = parse_toml(text, RECORD_FORMAT).map_err(|e| RecordFileRefused {
            line: 0,
            reason: e.reason,
        })?;
        let digest = digest_of(&raw);
        Self::from_raw(raw, digest)
    }

    fn from_raw(raw: Raw, digest: [u8; 32]) -> Result<Self, RecordFileRefused> {
        let mut rows: Vec<(SeatRecord, bool)> = Vec::new();
        for (index, row) in raw.record.into_iter().enumerate() {
            let bad = |reason| RecordFileRefused {
                line: index + 1,
                reason,
            };
            let row = parse_row(row).map_err(bad)?;
            if rows.len() >= MAX_RECORDS {
                return Err(bad("more records than the file may hold"));
            }
            if rows
                .iter()
                .any(|(r, _)| r.uid == row.0.uid && r.image.path == row.0.image.path)
            {
                return Err(bad("this program of this user is defined twice"));
            }
            rows.push(row);
        }
        Ok(Self { rows, digest })
    }

    /// The SHA-256 of what this file was read from: two files with the same digest give the same records.
    #[must_use]
    pub const fn digest(&self) -> &[u8; 32] {
        &self.digest
    }

    /// How many records the file holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Whether the file holds no record.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

/// One row: the record and whether its program takes a person's real input.
fn parse_row(row: RawRecord) -> Result<(SeatRecord, bool), &'static str> {
    let acting = match row.acting.as_str() {
        "person" => Acting::Person,
        "ai" => Acting::Ai,
        "machine" => Acting::Machine,
        _ => return Err("the acting is not person, ai or machine"),
    };
    let image = row.image;
    if !image.starts_with('/')
        || image.contains("..")
        || image.bytes().any(|b| b.is_ascii_control())
    {
        return Err("the program path is not an absolute canonical path");
    }
    let reference = |text: &str| Reference::parse(text).map_err(|_| "not a reference");
    let caller = reference(&row.caller)?;
    let seat = row
        .seat
        .as_deref()
        .map(|name| ParticipantName::parse(name).map_err(|_| "the seat name is not a name"))
        .transpose()?;
    let home = row.home.as_deref().map(reference).transpose()?;
    let principal = row
        .principal
        .as_deref()
        .map(|text| {
            reference(text).map(|id| PersonRef {
                id,
                kind: PartyKind::Person,
                frozen_copy: None,
            })
        })
        .transpose()?;
    if (acting == Acting::Person) != principal.is_none() {
        return Err("a person has no principal, an ai or a machine has one");
    }
    let audiences = row
        .audiences
        .iter()
        .map(|name| HostName::parse(name).map_err(|_| "an audience is not a host name"))
        .collect::<Result<Vec<_>, _>>()?;
    if row.person_input && acting != Acting::Person {
        return Err("only a person seat may take a person's real input");
    }
    let record = SeatRecord {
        uid: row.uid,
        image: ImageId {
            path: image,
            device: 0,
            inode: 0,
        },
        caller,
        acting,
        seat,
        home,
        principal,
        audiences,
    };
    Ok((record, row.person_input))
}

/// The digest of a record file read through the trusted reader: of the typed content in a fixed form, so two files with the same
/// content have the same digest whatever their spelling. Every field is length-prefixed (an option with a presence byte, a list with
/// its count), so no two different contents can write the same bytes (a `|` inside an image name changes nothing about the framing).
fn digest_of(raw: &Raw) -> [u8; 32] {
    fn text(hasher: &mut sha2::Sha256, value: &str) {
        hasher.update((value.len() as u64).to_be_bytes());
        hasher.update(value.as_bytes());
    }
    fn option(hasher: &mut sha2::Sha256, value: Option<&String>) {
        match value {
            Some(inner) => {
                hasher.update([1]);
                text(hasher, inner);
            }
            None => hasher.update([0]),
        }
    }
    let mut hasher = sha2::Sha256::new();
    hasher.update((raw.record.len() as u64).to_be_bytes());
    for r in &raw.record {
        text(&mut hasher, &r.acting);
        hasher.update(r.uid.to_be_bytes());
        text(&mut hasher, &r.image);
        text(&mut hasher, &r.caller);
        option(&mut hasher, r.seat.as_ref());
        option(&mut hasher, r.home.as_ref());
        option(&mut hasher, r.principal.as_ref());
        hasher.update((r.audiences.len() as u64).to_be_bytes());
        for audience in &r.audiences {
            text(&mut hasher, audience);
        }
        hasher.update([u8::from(r.person_input)]);
    }
    hasher.finalize().into()
}

impl SeatClasses for RecordFile {
    fn acting_of(&self, caller: &Reference) -> Result<Option<Acting>, RecordsError> {
        Ok(self
            .rows
            .iter()
            .find(|(r, _)| r.caller == *caller)
            .map(|(r, _)| r.acting))
    }
}

impl SeatRecords for RecordFile {
    fn record_of(
        &self,
        user: &UserId,
        image: &ImageId,
    ) -> Result<Option<SeatRecord>, RecordsError> {
        Ok(self
            .rows
            .iter()
            .find(|(r, _)| r.is_user(user) && r.image == *image)
            .map(|(r, _)| SeatRecord {
                image: image.clone(),
                ..r.clone()
            }))
    }

    fn takes_person_input(&self, image: &ImageId) -> Result<bool, RecordsError> {
        Ok(self
            .rows
            .iter()
            .any(|(r, input)| *input && r.image == *image))
    }
}

#[cfg(test)]
mod tests;
