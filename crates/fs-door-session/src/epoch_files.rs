//! The epoch store on key files: one NEW file per epoch value, never overwritten, never deleted.
//!
//! Pattern: Append-only log as a Memento store. The epoch `n` of a seat is the file `epoch.<seat>.<n>` in the private folder of the
//! door; the epoch of a seat is the highest `n` that exists. A name is created once and refused when it is there (the key-file part
//! never overwrites), so a write is a compare-and-swap by construction: two writers of the same `n` cannot both succeed, a lower
//! number can never be stored again, and nothing here deletes a file, also not when a seat is deleted: a seat that registers again
//! reads the epoch it had and never a lower one. Reading is a search for the end of the run of files (exponential, then binary), so
//! it needs only "is there" and the part answering `Gone` for a name that is not there; any other refusal is a failure. A file that
//! DISAPPEARS while the door lives is a failure too, never a lower epoch: the store keeps the highest epoch it has seen of each seat.
//! (Across a restart of the door only the files remember; an account that can delete them is the same-user limit of the README.)

use std::collections::HashMap;
use std::ffi::OsString;
use std::sync::Mutex;

use fs_connection_local_contract::names::ParticipantName;
use fs_core_os::{OsNode, PrivateFolder, Refusal, RefusedReason};
use fs_core_value::CheckedName as _;

use crate::epochs::{EpochStore, StoreFailure};

/// The bytes of an epoch file: the part refuses empty files, the content carries nothing (the name is the value).
const MARK: &[u8] = b"1";

/// The epoch store of the door over the key-file part of a node and the private folder of the door.
pub struct KeyFileEpochs<'a> {
    node: &'a dyn OsNode,
    folder: &'a PrivateFolder,
    /// The highest epoch of each seat this store has read or written: a run that is SHORTER than that (a file that disappeared) is a
    /// failure, never a fresh start.
    high: Mutex<HashMap<String, u64>>,
}

impl<'a> KeyFileEpochs<'a> {
    /// The store in this private folder, through the key-file part of this node.
    #[must_use]
    pub fn new(node: &'a dyn OsNode, folder: &'a PrivateFolder) -> Self {
        Self {
            node,
            folder,
            high: Mutex::new(HashMap::new()),
        }
    }

    fn name(seat: &ParticipantName, epoch: u64) -> OsString {
        OsString::from(format!("epoch.{}.{epoch}", seat.as_str()))
    }

    /// Whether epoch `n` of the seat exists: `Gone` is "no", any other refusal is a failure.
    fn exists(&self, seat: &ParticipantName, epoch: u64) -> Result<bool, StoreFailure> {
        match self
            .node
            .key_file()
            .read_key(self.folder, &Self::name(seat, epoch))
        {
            Ok(_) => Ok(true),
            Err(Refusal::Refused(RefusedReason::Gone)) => Ok(false),
            Err(_) => Err(StoreFailure),
        }
    }
}

impl KeyFileEpochs<'_> {
    /// The end of the run of files, found by search.
    fn scan(&self, seat: &ParticipantName) -> Result<u64, StoreFailure> {
        // epoch 0 is "no file": the run of files is 1..=top
        if !self.exists(seat, 1)? {
            return Ok(0);
        }
        // exponential search for a number that does not exist, then binary search for the end of the run
        let mut low = 1_u64;
        let mut high = 2_u64;
        while self.exists(seat, high)? {
            low = high;
            high = high.checked_mul(2).ok_or(StoreFailure)?;
        }
        while high - low > 1 {
            let middle = low + (high - low) / 2;
            if self.exists(seat, middle)? {
                low = middle;
            } else {
                high = middle;
            }
        }
        Ok(low)
    }

    /// Notes the epoch as the highest seen of the seat; a lower number than a seen one is a failure.
    fn note(&self, seat: &ParticipantName, epoch: u64) -> Result<u64, StoreFailure> {
        let mut high = self.high.lock().map_err(|_| StoreFailure)?;
        let seen = high.entry(seat.as_str().to_owned()).or_insert(0);
        if epoch < *seen {
            return Err(StoreFailure);
        }
        *seen = epoch;
        Ok(epoch)
    }
}

impl EpochStore for KeyFileEpochs<'_> {
    fn read(&self, seat: &ParticipantName) -> Result<u64, StoreFailure> {
        let found = self.scan(seat)?;
        self.note(seat, found)
    }

    /// Creates the file of the NEXT epoch: only `current + 1` is accepted (the run stays whole, a lower or a skipped number is
    /// refused), and the file is created, never overwritten, so a second writer of the same number fails.
    fn write(&self, seat: &ParticipantName, epoch: u64) -> Result<(), StoreFailure> {
        if epoch != self.read(seat)?.checked_add(1).ok_or(StoreFailure)? {
            return Err(StoreFailure);
        }
        self.node
            .key_file()
            .write_key(self.folder, &Self::name(seat, epoch), MARK)
            .map_err(|_| StoreFailure)?;
        self.note(seat, epoch).map(|_| ())
    }
}
