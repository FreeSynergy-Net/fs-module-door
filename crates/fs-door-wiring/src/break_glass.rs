//! The break-glass reopen: a root-owned file on this machine reopens ONE named stop when no module can.
//!
//! Pattern: Decorator of the read-only port [`StopSource`], over three ports: the file that names a stop ([`NamedStop`], the real one is
//! [`TrustedFileNamed`]), the door's own durable record of stops ([`StopLedger`]) and the audit. It can only turn "stopped" or "unreadable"
//! into "open", never the other way.
//!
//! * The guard READS a stop: the file must name the id of the stop that is pulled now (ids only grow, so a leftover file never reopens a
//!   later stop).
//! * The guard is DOWN or corrupt (`Err`): the file may reopen only when it names the last stop id the door itself recorded, never an id
//!   the guard or the file claims; the reopen is written to the ledger first ("used for N"), so the same file never reopens an unreadable
//!   guard again, not even after a restart; it lasts only while the guard stays unreadable (when the guard reads again, its reading wins at
//!   once); a ledger without a record, or one that cannot be read or written, keeps the stop in force.
//!
//! Every reopen is audited with the facts of the file (owner, mode, device, inode, time) once per stop id and episode. Any problem leaves
//! the inner answer as it is, which is the safe side.
//!
//! ```toml
//! format = "fs-break-glass/1"
//! stop = 7          # the id of the stop to reopen (the id of the stop log line)
//! ```

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use fs_core_os::PathFloor;
use fs_door_guard::{StopReading, StopSource, StopState, StopUnreadable};
use fs_door_signing::{FileFacts, read_trusted_toml_with_facts};
use serde::Deserialize;

/// The format key of the file.
pub const FORMAT: &str = "fs-break-glass/1";

/// The longest file, in bytes.
const MAX_FILE: u64 = 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[allow(dead_code, reason = "the format key is checked by the reader")]
    format: String,
    stop: u64,
}

/// The file that names the stop to reopen, read at every question.
pub trait NamedStop: Send + Sync {
    /// The id the file names and what the door saw of the file; `None` when there is no trusted file (missing, loose, foreign, wrong).
    fn named(&self) -> Option<(u64, FileFacts)>;
}

/// The door's own durable record of stops (the store of the monotonic epoch lives beside it): never the guard's, never the file's word.
pub trait StopLedger: Send + Sync {
    /// The id of the last stop the door recorded; `None` without a record (a fresh or unreadable store).
    fn last_stop(&self) -> Option<u64>;

    /// The id the break-glass was already used for; `None` without a record.
    fn used_for(&self) -> Option<u64>;

    /// Records "break-glass used for `id`" durably, as ONE atomic check-and-record: `false` when a use is already recorded for `id` or
    /// it could not be written (then nothing reopens), so two door sources on one ledger cannot both reopen.
    fn record_used(&self, id: u64) -> bool;
}

/// The audit of a reopen.
pub trait BreakGlassAudit: Send + Sync {
    /// The file `path` reopened the stop `id`; `file` is what the door saw of the file it read, taken from the open handle. Called ONCE
    /// per stop id.
    fn reopened(&self, id: u64, path: &Path, file: &FileFacts);

    /// The file `path` reopened the stop `id` while the guard was unreadable; `file` as above. Called once per episode.
    fn reopened_unreadable(&self, id: u64, path: &Path, file: &FileFacts);
}

/// The real file: root-owned, no group or other rights, judged by handle under the system place, read at every question.
pub struct TrustedFileNamed {
    file: PathBuf,
}

impl TrustedFileNamed {
    /// The file at `file` (a path below the system data place: any other path names nothing).
    #[must_use]
    pub fn new(file: impl Into<PathBuf>) -> Self {
        Self { file: file.into() }
    }

    /// The path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.file
    }
}

impl NamedStop for TrustedFileNamed {
    fn named(&self) -> Option<(u64, FileFacts)> {
        let floor = PathFloor::System {
            anchors: vec![PathBuf::from(fs_core_os::SYSTEM_DATA)],
        };
        read_trusted_toml_with_facts::<File>(&self.file, &floor, FORMAT, MAX_FILE)
            .ok()
            .map(|(file, facts)| (file.stop, facts))
    }
}

/// What this process has already audited and reopened.
#[derive(Default)]
struct Memory {
    /// The stop id audited for a readable stop.
    audited: Option<u64>,
    /// The stop id of the running episode of an unreadable guard that the file reopened.
    episode: Option<u64>,
}

/// A stop source that the break-glass file can reopen.
pub struct BreakGlassStop<S, F, L, A> {
    inner: S,
    file: F,
    ledger: L,
    audit: A,
    path: PathBuf,
    memory: Mutex<Memory>,
}

impl<S, F, L, A> BreakGlassStop<S, F, L, A> {
    /// The decorator over `inner`; `path` is only what the audit names.
    #[must_use]
    pub fn new(inner: S, file: F, ledger: L, audit: A, path: impl Into<PathBuf>) -> Self {
        Self {
            inner,
            file,
            ledger,
            audit,
            path: path.into(),
            memory: Mutex::new(Memory::default()),
        }
    }
}

fn open_reading(id: u64) -> StopReading {
    StopReading {
        state: StopState::Open,
        age: std::time::Duration::ZERO,
        id,
    }
}

impl<S: StopSource, F: NamedStop, L: StopLedger, A: BreakGlassAudit> StopSource
    for BreakGlassStop<S, F, L, A>
{
    fn reading(&self) -> Result<StopReading, StopUnreadable> {
        let mut memory = self.memory.lock().unwrap_or_else(PoisonError::into_inner);
        match self.inner.reading() {
            Ok(reading) => {
                // the guard reads again: its reading wins and the episode ends
                memory.episode = None;
                if !matches!(reading.state, StopState::Stopped(_)) || reading.id == 0 {
                    return Ok(reading);
                }
                match self.file.named() {
                    Some((named, facts)) if named == reading.id => {
                        if memory.audited != Some(reading.id) {
                            memory.audited = Some(reading.id);
                            self.audit.reopened(reading.id, &self.path, &facts);
                        }
                        Ok(StopReading {
                            state: StopState::Open,
                            ..reading
                        })
                    }
                    _ => Ok(reading),
                }
            }
            Err(unreadable) => {
                if let Some(id) = memory.episode {
                    return Ok(open_reading(id));
                }
                let Some((named, facts)) = self.file.named() else {
                    return Err(unreadable);
                };
                let recorded = self.ledger.last_stop();
                if recorded != Some(named) || named == 0 || self.ledger.used_for() == Some(named) {
                    return Err(unreadable);
                }
                if !self.ledger.record_used(named) {
                    return Err(unreadable);
                }
                memory.episode = Some(named);
                self.audit.reopened_unreadable(named, &self.path, &facts);
                Ok(open_reading(named))
            }
        }
    }
}
