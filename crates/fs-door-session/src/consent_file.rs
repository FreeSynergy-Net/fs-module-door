//! The consents of the owners, read from one root-owned TOML file.
//!
//! Pattern: Repository (read-only) over a typed TOML file, read by the ONE trusted reader of the door (like the seat file): the whole
//! way and the file judged by handle, no link followed, read once, bounded, `format` the first key, unknown fields refused. A file
//! that does not read is refused as a whole, and then NO AI seat logs in (fail closed). WRITING is the human-only words of the door
//! (see [`crate::ConsentBook`]); this crate never edits the file.
//!
//! ```toml
//! format = "fs-consents/1"
//!
//! [[consent]]
//! seat = "claude-reader"        # the seat the consent is for
//! owner = "urn:uuid:..."        # the person who consented: the voucher of the seat
//! until_ms = 1798761600000      # the first instant it no longer holds, in milliseconds since 1970 UTC
//! ```

use std::path::{Path, PathBuf};

use fs_connection_local_contract::names::ParticipantName;
use fs_core_os::PathFloor;
use fs_core_time::Utc;
use fs_core_value::{CheckedName as _, PartyKind, PersonRef, Reference};
use fs_door_signing::read_trusted_toml;
#[cfg(test)]
use fs_format_toml::parse_toml;
use serde::Deserialize;

use crate::consent::{Consent, Consents, ConsentsFailure};

/// The longest consent file, in bytes.
pub const MAX_CONSENT_FILE: u64 = 256 * 1024;
/// The most consents one file may hold (a compiled ceiling).
pub const MAX_CONSENTS: usize = 1024;
/// The format key of the file.
pub const CONSENT_FORMAT: &str = "fs-consents/1";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    #[allow(
        dead_code,
        reason = "the format key is checked by the reader before the fields are read"
    )]
    format: String,
    #[serde(default)]
    consent: Vec<RawConsent>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConsent {
    seat: String,
    owner: String,
    until_ms: i64,
}

/// The consent file was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConsentFileRefused {
    /// The 1-based consent (the n-th `[[consent]]`), `0` when the file as a whole was refused.
    pub line: usize,
    /// What is wrong.
    pub reason: &'static str,
}

/// The consents of one parsed file.
#[derive(Clone, Debug, Default)]
pub struct ConsentFile {
    rows: Vec<Consent>,
}

impl ConsentFile {
    /// Reads the file of the installation: owned by root, on a way only root owns below `fs_core_os::SYSTEM_DATA`.
    ///
    /// # Errors
    /// [`ConsentFileRefused`].
    pub fn load_system(path: &Path) -> Result<Self, ConsentFileRefused> {
        Self::load(
            path,
            &PathFloor::System {
                anchors: vec![PathBuf::from(fs_core_os::SYSTEM_DATA)],
            },
        )
    }

    pub(crate) fn load(path: &Path, floor: &PathFloor) -> Result<Self, ConsentFileRefused> {
        let raw: Raw =
            read_trusted_toml(path, floor, CONSENT_FORMAT, MAX_CONSENT_FILE).map_err(|e| {
                ConsentFileRefused {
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
    pub(crate) fn parse(text: &str) -> Result<Self, ConsentFileRefused> {
        let raw: Raw = parse_toml(text, CONSENT_FORMAT).map_err(|e| ConsentFileRefused {
            line: 0,
            reason: e.reason,
        })?;
        Self::from_raw(raw)
    }

    fn from_raw(raw: Raw) -> Result<Self, ConsentFileRefused> {
        let mut rows: Vec<Consent> = Vec::new();
        for (index, row) in raw.consent.into_iter().enumerate() {
            let bad = |reason| ConsentFileRefused {
                line: index + 1,
                reason,
            };
            let seat = ParticipantName::parse(&row.seat)
                .map_err(|_| bad("the seat name is not a name"))?;
            let owner =
                Reference::parse(&row.owner).map_err(|_| bad("the owner is not a reference"))?;
            if rows.len() >= MAX_CONSENTS {
                return Err(bad("more consents than the file may hold"));
            }
            if rows.iter().any(|c| c.seat == seat) {
                return Err(bad("the seat has two consents"));
            }
            rows.push(Consent {
                seat,
                owner: PersonRef {
                    id: owner,
                    kind: PartyKind::Person,
                    frozen_copy: None,
                },
                until: Utc::from_millis(row.until_ms),
            });
        }
        Ok(Self { rows })
    }

    /// The consents of the file, in file order.
    #[must_use]
    pub fn rows(&self) -> &[Consent] {
        &self.rows
    }

    /// How many consents the file holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Whether the file holds no consent.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

impl Consents for ConsentFile {
    fn consent(&self, seat: &ParticipantName) -> Result<Option<Consent>, ConsentsFailure> {
        Ok(self.rows.iter().find(|c| &c.seat == seat).cloned())
    }
}
