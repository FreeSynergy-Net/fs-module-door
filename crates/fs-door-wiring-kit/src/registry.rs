//! A guard registry held in memory, for rows.
//!
//! Pattern: Fake (a test double of the `GuardRegistry` port): every guard it holds is bound to every target.

use fs_door_guard::{
    Digest, GuardRef, GuardRegistry, GuardRevision, HighWaterMark, RegistryError, Target,
    guard_set_digest,
};

/// The guards bound at one revision. With no guard and revision 0 it is the registry of the first start of a door.
#[derive(Clone, Default)]
pub struct TestRegistry {
    /// The revision it answers.
    pub revision: u64,
    /// The guards it holds.
    pub guards: Vec<GuardRef>,
}

impl TestRegistry {
    /// The mark that equals this registry's state (revision, count, digest).
    #[must_use]
    pub fn mark(&self) -> HighWaterMark {
        HighWaterMark::new(
            GuardRevision::new(self.revision),
            self.guards.len() as u64,
            guard_set_digest(&self.guards),
        )
    }
}

impl GuardRegistry for TestRegistry {
    fn revision(&self) -> Result<GuardRevision, RegistryError> {
        Ok(GuardRevision::new(self.revision))
    }

    fn bound_count(&self, _rev: GuardRevision) -> Result<u64, RegistryError> {
        Ok(self.guards.len() as u64)
    }

    fn digest(&self, _rev: GuardRevision) -> Result<Digest, RegistryError> {
        Ok(guard_set_digest(&self.guards))
    }

    fn guards(
        &self,
        _rev: GuardRevision,
        _target: &Target,
    ) -> Result<Vec<GuardRef>, RegistryError> {
        Ok(self.guards.clone())
    }
}
