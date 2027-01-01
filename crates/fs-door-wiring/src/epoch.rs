//! The rights epoch of the door follows what the door reads: a changed seat record file raises it.
//!
//! Pattern: Observer over a read-only store (`RecordWatch` reloads the file and tells the raiser when its content changed) with a Port
//! for the raiser (`EpochRaiser`, implemented by the minter) and one for the announcement (`EpochSink`). A stamp made before a change
//! is older than the epoch the clients hear afterwards, so every host refuses it: a seat taken away takes its stamps with it.

use fs_core_os::UserId;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use fs_core_os::PathFloor;
use fs_door_client::SignedEpoch;
use fs_door_service::{MintError, Minter};

use crate::{ImageId, RecordFile, RecordsError, SeatClasses, SeatRecord, SeatRecords};
use fs_connection_local_contract::Acting;
use fs_core_value::Reference;

/// Whatever raises the rights epoch of the door and gives the signed event to announce.
pub trait EpochRaiser: Send + Sync {
    /// Raises the epoch by one.
    ///
    /// # Errors
    /// [`MintError`] when the event cannot be signed (the door then keeps the new epoch and the caller retries the announcement).
    fn raise(&self) -> Result<SignedEpoch, MintError>;
}

impl EpochRaiser for Minter {
    fn raise(&self) -> Result<SignedEpoch, MintError> {
        self.raise_epoch()
    }
}

/// Where the door announces a new epoch: the hosts hear it through their door clients.
pub trait EpochSink: Send + Sync {
    /// Gives the signed event to every host that listens.
    fn announce(&self, event: &SignedEpoch);
}

/// What `RecordWatch::reload` did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Reloaded {
    /// The content is the same: nothing changed, the epoch stays.
    Same,
    /// The content changed: the new records are in force and the epoch was raised and announced.
    Changed,
    /// The file is refused: the door knows NO seat now (fail closed) and the epoch was raised and announced.
    Closed,
}

/// What the watch holds: the records in force and whether an epoch raise is still owed.
struct State {
    file: RecordFile,
    owed: bool,
}

/// The seat records of the door, reloadable. Every change of what the door knows about a program raises the epoch, and a file that is
/// refused closes the door instead of keeping the old records. When a raise fails the door is CLOSED (no seat) and the raise is owed:
/// every later reload retries it first, so a seat that was taken away never keeps its stamps because an event could not be signed.
pub struct RecordWatch<'a> {
    path: PathBuf,
    floor: PathFloor,
    raiser: &'a dyn EpochRaiser,
    sink: &'a dyn EpochSink,
    state: Mutex<State>,
}

impl<'a> RecordWatch<'a> {
    /// Reads the file once; a file that is refused at the start is an empty book (no seat), never a default.
    #[must_use]
    pub fn open(
        path: &Path,
        floor: PathFloor,
        raiser: &'a dyn EpochRaiser,
        sink: &'a dyn EpochSink,
    ) -> Self {
        let file = RecordFile::load(path, &floor).unwrap_or_default();
        Self {
            path: path.to_path_buf(),
            floor,
            raiser,
            sink,
            state: Mutex::new(State { file, owed: false }),
        }
    }

    /// Reads the file again and raises the epoch when what the door knows changed.
    ///
    /// # Errors
    /// [`MintError`] when an epoch event cannot be signed: the door is then CLOSED (no seat) and the raise is retried by the next reload.
    pub fn reload(&self) -> Result<Reloaded, MintError> {
        let loaded = RecordFile::load(&self.path, &self.floor);
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if state.owed {
            // The owed raise covers this change too: the file read now is put in force under that one event, never under a second.
            let event = self.raiser.raise()?;
            state.owed = false;
            self.sink.announce(&event);
            return Ok(match loaded {
                Ok(file) => {
                    state.file = file;
                    Reloaded::Changed
                }
                Err(_) => Reloaded::Closed,
            });
        }
        let (next, outcome) = match loaded {
            Ok(file) if file.digest() == state.file.digest() => return Ok(Reloaded::Same),
            Ok(file) => (file, Reloaded::Changed),
            // already closed: a file that stays refused changes nothing, so it raises nothing again
            Err(_) if state.file.is_empty() => return Ok(Reloaded::Same),
            Err(_) => (RecordFile::default(), Reloaded::Closed),
        };
        // The new records are put in force only after the event is signed; when it cannot be, the door is closed at once.
        match self.raiser.raise() {
            Ok(event) => {
                state.file = next;
                drop(state);
                self.sink.announce(&event);
                Ok(outcome)
            }
            Err(error) => {
                state.file = RecordFile::default();
                state.owed = true;
                Err(error)
            }
        }
    }
}

impl SeatClasses for RecordWatch<'_> {
    fn acting_of(&self, caller: &Reference) -> Result<Option<Acting>, RecordsError> {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .file
            .acting_of(caller)
    }
}

impl SeatRecords for RecordWatch<'_> {
    fn record_of(
        &self,
        user: &UserId,
        image: &ImageId,
    ) -> Result<Option<SeatRecord>, RecordsError> {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .file
            .record_of(user, image)
    }

    fn takes_person_input(&self, image: &ImageId) -> Result<bool, RecordsError> {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .file
            .takes_person_input(image)
    }
}
