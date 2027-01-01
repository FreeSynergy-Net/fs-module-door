//! In-memory seat records.
//!
//! Pattern: Fake (a test double of the `SeatRecords` port). Deviation: none.

use fs_connection_local_contract::Acting;
use fs_core_os::UserId;
use fs_core_value::Reference;
use fs_door_wiring::{ImageId, RecordsError, SeatClasses, SeatRecord, SeatRecords};

/// Records held in memory, with the images that take a person's input.
#[derive(Clone, Debug, Default)]
pub struct InMemoryRecords {
    /// The records.
    pub records: Vec<SeatRecord>,
    /// The programs that take a person's real input.
    pub input_images: Vec<ImageId>,
    /// When true every read fails (an unreadable store).
    pub broken: bool,
}

impl SeatClasses for InMemoryRecords {
    fn acting_of(&self, caller: &Reference) -> Result<Option<Acting>, RecordsError> {
        if self.broken {
            return Err(RecordsError);
        }
        Ok(self
            .records
            .iter()
            .find(|record| record.caller == *caller)
            .map(|record| record.acting))
    }
}

impl SeatRecords for InMemoryRecords {
    fn record_of(
        &self,
        user: &UserId,
        image: &ImageId,
    ) -> Result<Option<SeatRecord>, RecordsError> {
        if self.broken {
            return Err(RecordsError);
        }
        Ok(self
            .records
            .iter()
            .find(|record| record.is_user(user) && record.image == *image)
            .cloned())
    }

    fn takes_person_input(&self, image: &ImageId) -> Result<bool, RecordsError> {
        if self.broken {
            return Err(RecordsError);
        }
        Ok(self.input_images.contains(image))
    }
}
