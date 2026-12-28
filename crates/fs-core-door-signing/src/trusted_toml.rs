//! The ONE reader of the root-owned TOML files of the door (the seat file, the seat record file, the signed plan).
//!
//! Pattern: Facade over the foreign `toml` crate (used unchanged, no default features) with a Chain of fail-closed checks: the file is
//! judged by the trusted-path part (the whole way and the file by handle, no link followed), read ONCE from the judged handle under a
//! size bound, must start with its `format` key (the first key of every such file: `format = "fs-seats/1"`), and is read into a TYPED
//! struct of the caller. The caller's struct must say `#[serde(deny_unknown_fields)]` and must not use `flatten` or untagged enums
//! (both switch the strictness off silently). A file that does not read is refused AS A WHOLE; nothing here has a default.

use std::io::Read as _;
use std::path::Path;

use fs_core_format_toml::{TomlRefused, parse_toml};
use fs_core_os::{PathFloor, PathTarget};
use serde::de::DeserializeOwned;

const fn refuse(reason: &'static str) -> TomlRefused {
    TomlRefused { reason }
}

/// Reads `path` into `T` after the checks named in the module text.
///
/// `format` is the value the first key `format` must have; `max_bytes` bounds the file (the read stops one byte past it).
///
/// # Errors
/// [`TomlRefused`]: the path is not trusted or not readable, the file is longer than the bound, is not text, does not start with its
/// `format` key, names another format, or does not fit `T` (an unknown field, a missing field, a wrong type, a duplicate key).
pub fn read_trusted_toml<T: DeserializeOwned>(
    path: &Path,
    floor: &PathFloor,
    format: &str,
    max_bytes: u64,
) -> Result<T, TomlRefused> {
    read_trusted_toml_with_facts(path, floor, format, max_bytes).map(|(value, _)| value)
}

/// What the door saw of the file it read, taken from the SAME open handle that was read (never from the path again): for the audit line of
/// a word that acts on the file's say-so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileFacts {
    /// The owner (user id).
    pub owner: u32,
    /// The permission bits (the low 12 bits of the mode).
    pub mode: u32,
    /// The device and the inode: the identity of the file.
    pub device: u64,
    /// The inode.
    pub inode: u64,
    /// The time of the last change, in seconds since the epoch.
    pub modified: i64,
}

/// [`read_trusted_toml`] and the facts of the open file.
///
/// # Errors
/// As [`read_trusted_toml`].
pub fn read_trusted_toml_with_facts<T: DeserializeOwned>(
    path: &Path,
    floor: &PathFloor,
    format: &str,
    max_bytes: u64,
) -> Result<(T, FileFacts), TomlRefused> {
    let node = fs_core_os::this_node();
    let judged = node
        .trusted_path()
        .judge(path, floor, PathTarget::File)
        .map_err(|_| refuse("the file is missing or not on a trusted path"))?;
    let file = node
        .file_handle()
        .reopen_for_read(&judged)
        .map_err(|_| refuse("the file cannot be opened"))?;
    let facts = facts_of(&file)?;
    let mut text = String::new();
    file.take(max_bytes + 1)
        .read_to_string(&mut text)
        .map_err(|_| refuse("the file does not read as text"))?;
    if u64::try_from(text.len()).unwrap_or(u64::MAX) > max_bytes {
        return Err(refuse("the file is too long"));
    }
    parse_toml(&text, format).map(|value| (value, facts))
}

/// The facts of an open file (owner, mode, device, inode, time of the last change), from the handle.
#[cfg(unix)]
fn facts_of(file: &std::fs::File) -> Result<FileFacts, TomlRefused> {
    use std::os::unix::fs::MetadataExt as _;
    let meta = file
        .metadata()
        .map_err(|_| refuse("the file cannot be inspected"))?;
    Ok(FileFacts {
        owner: meta.uid(),
        mode: meta.mode() & 0o7777,
        device: meta.dev(),
        inode: meta.ino(),
        modified: meta.mtime(),
    })
}

/// Other systems have no owner, mode and inode of a file in this sense: the reader refuses (fail closed) until a platform part reads them.
#[cfg(not(unix))]
fn facts_of(_file: &std::fs::File) -> Result<FileFacts, TomlRefused> {
    Err(refuse("the facts of a file are not read on this system"))
}
