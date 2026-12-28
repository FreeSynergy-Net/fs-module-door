//! `TrustedKeys`: the pinned keys of the installation, read from one root-owned, read-only file.
//!
//! Pattern: Value object over a strict parser. The file is the whole trust: a fingerprint, a role, a validity window and the public
//! key of each entry, the revoked fingerprints (they win), and the latest time seen (a clock that is behind it refuses).
//!
//! The file is lines: `fs-signing-keys/1`, `latest-seen <ms>`, `key <role> <fingerprint> <not-before-ms> <not-after-ms or -> <key hex>`
//! and `revoked <fingerprint>`. Fingerprints are lower-case hex. A line that is none of these, a double entry or a file over the
//! bound is refused as a whole.

use std::io::Read;
use std::path::{Path, PathBuf};

use fs_core_os::{PathFloor, PathTarget};

use fs_core_time::Utc;

use crate::{Reason, Refused, Role};

/// The largest key file read, in bytes.
pub const MAX_KEY_FILE: u64 = 256 * 1024;
/// The most lines of a key file.
pub const MAX_LINES: usize = 256;
/// The largest public key of one entry, in bytes.
pub const MAX_KEY_BYTES: usize = 16 * 1024;

const HEADER: &str = "fs-signing-keys/1";

/// One pinned key.
#[derive(Clone, Debug)]
pub struct Entry {
    pub(crate) role: Role,
    pub(crate) fingerprint: String,
    pub(crate) not_before: i64,
    pub(crate) not_after: Option<i64>,
    pub(crate) key: Vec<u8>,
}

/// The pinned keys, the revoked fingerprints and the latest time seen.
#[derive(Clone, Debug, Default)]
pub struct TrustedKeys {
    pub(crate) entries: Vec<Entry>,
    pub(crate) revoked: Vec<String>,
    pub(crate) latest_seen: i64,
}

fn hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || text.is_empty() {
        return None;
    }
    text.as_bytes()
        .chunks(2)
        .map(|pair| {
            let high = char::from(pair[0]).to_digit(16)?;
            let low = char::from(pair[1]).to_digit(16)?;
            u8::try_from(high * 16 + low).ok()
        })
        .collect()
}

fn fingerprint(text: &str) -> Option<String> {
    // 40 hex digits (a version 4 key) or 64 (a version 6 key)
    let clean = (text.len() == 40 || text.len() == 64)
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    clean.then(|| text.to_owned())
}

impl TrustedKeys {
    /// No keys: everything is refused.
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// The keys of a text, for the rows of another crate that run as an ordinary user (a really signed plan checked end to end). Behind the
    /// test cfg like the kit of the OS part: a release build with the cfg does not compile at all, so no shipped build can name it.
    ///
    /// # Errors
    /// [`Refused`] (reason `KeyFile`) for anything that is not exactly the format.
    #[cfg(fs_core_os_fake)]
    pub fn from_text_for_kit(text: &str) -> Result<Self, Refused> {
        Self::parse(text)
    }

    /// Reads the text of a key file, strictly. Crate-private: the only public way to trust keys is [`TrustedKeys::load_system`].
    ///
    /// # Errors
    /// [`Refused`] (reason `KeyFile`) for anything that is not exactly the format.
    pub(crate) fn parse(text: &str) -> Result<Self, Refused> {
        let bad = || Refused::because(Reason::KeyFile);
        let mut lines = text.lines();
        if lines.next() != Some(HEADER) {
            return Err(bad());
        }
        let mut keys = Self::default();
        let mut seen_latest = false;
        for (count, line) in lines.enumerate() {
            if count >= MAX_LINES {
                return Err(bad());
            }
            let parts: Vec<&str> = line.split(' ').collect();
            match parts.as_slice() {
                ["latest-seen", ms] if !seen_latest => {
                    keys.latest_seen = ms.parse().map_err(|_| bad())?;
                    seen_latest = true;
                }
                ["revoked", print] => {
                    keys.revoked.push(fingerprint(print).ok_or_else(bad)?);
                }
                ["key", role, print, before, after, key] => {
                    let print = fingerprint(print).ok_or_else(bad)?;
                    if keys.entries.iter().any(|e| e.fingerprint == print) {
                        return Err(bad());
                    }
                    let key = hex(key)
                        .filter(|k| k.len() <= MAX_KEY_BYTES)
                        .ok_or_else(bad)?;
                    keys.entries.push(Entry {
                        role: Role::parse(role).ok_or_else(bad)?,
                        fingerprint: print,
                        not_before: before.parse().map_err(|_| bad())?,
                        not_after: match *after {
                            "-" => None,
                            ms => Some(ms.parse().map_err(|_| bad())?),
                        },
                        key,
                    });
                }
                _ => return Err(bad()),
            }
        }
        Ok(keys)
    }

    /// Reads the key file at `path`: the whole way and the file are judged by the trusted-path part of the node of this build (by
    /// handle, no link followed, `floor` says who may own the way), and the file is read once from that judged handle up to
    /// [`MAX_KEY_FILE`]. A family whose node has no such part refuses (fail closed).
    ///
    /// # Errors
    /// [`Refused`]: `NoKeys` when the file is missing, not on a trusted path, not owned as the floor says or writable; `KeyFile` when
    /// it does not read.
    pub(crate) fn load(path: &Path, floor: &PathFloor) -> Result<Self, Refused> {
        let refuse = || Refused::because(Reason::NoKeys);
        let node = fs_core_os::this_node();
        let judged = node
            .trusted_path()
            .judge(path, floor, PathTarget::File)
            .map_err(|_| refuse())?;
        let file = node
            .file_handle()
            .reopen_for_read(&judged)
            .map_err(|_| refuse())?;
        let mut text = String::new();
        file.take(MAX_KEY_FILE + 1)
            .read_to_string(&mut text)
            .map_err(|_| Refused::because(Reason::KeyFile))?;
        if u64::try_from(text.len()).unwrap_or(u64::MAX) > MAX_KEY_FILE {
            return Err(Refused::because(Reason::KeyFile));
        }
        Self::parse(&text)
    }

    /// The key file of the installation: owned by root, on a way only root owns below the one compiled place of package-owned data
    /// (`fs_core_os::SYSTEM_DATA`, the single anchor of the system floor; the file's own folder is never the anchor, so a path outside
    /// that place is refused). This is the ONLY public way to get trusted keys: no caller can build trust from a text or from a file
    /// of its own user.
    ///
    /// # Errors
    /// As [`TrustedKeys::load`].
    pub fn load_system(path: &Path) -> Result<Self, Refused> {
        Self::load(
            path,
            &PathFloor::System {
                anchors: vec![PathBuf::from(fs_core_os::SYSTEM_DATA)],
            },
        )
    }

    /// Whether a key with this fingerprint (lower-case hex) is pinned for `role` and could sign at `now`: the clock is believable, the key
    /// is not revoked (the revoked list wins) and `now` lies inside its window. It says what [`verify_detached`](crate::verify_detached)
    /// would accept of the KEY; it checks no signature.
    #[must_use]
    pub fn pins(&self, role: Role, fingerprint: &str, now: Utc) -> bool {
        let at = now.millis();
        self.clock_ok(now)
            && !self.revoked.iter().any(|revoked| revoked == fingerprint)
            && self.entries.iter().any(|entry| {
                entry.role == role
                    && entry.fingerprint == fingerprint
                    && at >= entry.not_before
                    && entry.not_after.is_none_or(|end| at <= end)
            })
    }

    /// Whether the clock may be believed: not behind the latest time the file has seen.
    #[must_use]
    pub fn clock_ok(&self, now: Utc) -> bool {
        now.millis() >= self.latest_seen
    }
}
