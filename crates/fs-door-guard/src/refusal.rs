//! The no of the door: who, and a code from a closed set.
//!
//! Pattern: Result Object - a refusal names the operator and a stable code; the caller outside the door hears only the equal refusal (S9),
//! never this reason.

use fs_core_code::ErrorCode;

use super::OperatorRef;

/// Pattern: Value Object over a closed set - why the door refuses. Every failure of the registry, every unknown kind, panic
/// and timeout is one of these (fail closed).
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RefusalCode {
    /// A guard said no.
    Refused,
    /// A guard could not decide (`Open`): at the top that is a refusal, never a pass by waiting.
    Open,
    /// The registry could not be read.
    RegistryUnreadable,
    /// The registry did not answer in time.
    RegistryTimedOut,
    /// The registry is not ready (its module is down or not started): "guard registry not ready".
    RegistryNotReady,
    /// A bound guard is of a kind this build does not know.
    UnknownKind,
    /// A guard or the floor panicked, or its facts could not be read.
    GuardFailed,
    /// A stored guard failed the check at load (a NOT, a bad tree): refused as a whole.
    GuardMalformed,
    /// The compiled actors floor said no.
    FloorRefused,
    /// The store's revision, count or digest of bound guards is not the mark's: rollback, silent delete, swap or an unwritten change.
    Vanished,
    /// The mark could not be read from its source (the host's owner-only file): no mark, no pass.
    MarkUnreadable,
    /// The registry revision moved while the step ran: one snapshot per step, so it refuses.
    Moved,
    /// A pass was used for another target.
    WrongTarget,
    /// A pass was used by another actor.
    WrongActor,
    /// A pass was used after the registry revision moved on.
    Stale,
    /// A module operator said no.
    ModuleRefused,
    /// A module operator could not decide (`Unknown`): refused, never a pass by waiting.
    ModuleOpen,
    /// A module operator panicked.
    ModuleFailed,
    /// A module operator ran over its time bound.
    ModuleTimedOut,
    /// The emergency stop is pulled for this actor.
    Stopped,
    /// The state of the stop cannot be read.
    StopUnreadable,
    /// The state of the stop was read longer ago than the ceiling.
    StopStale,
}

impl RefusalCode {
    /// Every code, once.
    pub const ALL: [Self; 22] = [
        Self::Refused,
        Self::Open,
        Self::RegistryUnreadable,
        Self::RegistryTimedOut,
        Self::RegistryNotReady,
        Self::UnknownKind,
        Self::GuardFailed,
        Self::GuardMalformed,
        Self::FloorRefused,
        Self::Vanished,
        Self::MarkUnreadable,
        Self::Moved,
        Self::WrongTarget,
        Self::WrongActor,
        Self::Stale,
        Self::ModuleRefused,
        Self::ModuleOpen,
        Self::ModuleFailed,
        Self::ModuleTimedOut,
        Self::Stopped,
        Self::StopUnreadable,
        Self::StopStale,
    ];

    /// Whether the cause is the registry being away (503) and not a decision (403).
    #[must_use]
    pub fn is_unavailable(self) -> bool {
        matches!(
            self,
            Self::RegistryUnreadable
                | Self::RegistryTimedOut
                | Self::RegistryNotReady
                | Self::MarkUnreadable
                | Self::StopUnreadable
                | Self::StopStale
        )
    }
}

impl ErrorCode for RefusalCode {
    const PREFIX: &'static str = "door-";
    const ALL: &'static [Self] = &RefusalCode::ALL;

    fn as_str(self) -> &'static str {
        match self {
            Self::Refused => "refused",
            Self::Open => "open",
            Self::RegistryUnreadable => "registry-unreadable",
            Self::RegistryTimedOut => "registry-timed-out",
            Self::RegistryNotReady => "registry-not-ready",
            Self::UnknownKind => "unknown-kind",
            Self::GuardFailed => "guard-failed",
            Self::GuardMalformed => "guard-malformed",
            Self::FloorRefused => "floor-refused",
            Self::Vanished => "vanished",
            Self::MarkUnreadable => "mark-unreadable",
            Self::Moved => "moved",
            Self::WrongTarget => "wrong-target",
            Self::WrongActor => "wrong-actor",
            Self::Stale => "stale",
            Self::ModuleRefused => "module-refused",
            Self::ModuleOpen => "module-open",
            Self::ModuleFailed => "module-failed",
            Self::ModuleTimedOut => "module-timed-out",
            Self::Stopped => "stopped",
            Self::StopUnreadable => "stop-unreadable",
            Self::StopStale => "stop-stale",
        }
    }
}

/// Which part of the mark differed from the store (the detail of a `Vanished` refusal, for the person).
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Differed {
    /// The revision differs (a rollback, or a revision the command did not write).
    GuardRevision,
    /// The count of bound guards differs (a silent delete).
    Count,
    /// The digest of the guard set differs (a swap).
    Digest,
}

/// Pattern: Result Object - the no of the door: WHICH operator said it (`by`), a [`RefusalCode`] and, for a mark mismatch, which part differed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    by: OperatorRef,
    code: RefusalCode,
    differed: Option<Differed>,
}

impl Refused {
    /// A refusal by `by` with `code`.
    #[must_use]
    pub fn new(by: OperatorRef, code: RefusalCode) -> Self {
        Self {
            by,
            code,
            differed: None,
        }
    }

    /// A `Vanished` refusal by `by` that says which part of the mark differed.
    #[must_use]
    pub fn vanished(by: OperatorRef, part: Differed) -> Self {
        Self {
            by,
            code: RefusalCode::Vanished,
            differed: Some(part),
        }
    }

    /// For a mark mismatch: which part differed; `None` for every other refusal.
    #[must_use]
    pub fn differed(&self) -> Option<Differed> {
        self.differed
    }

    /// The operator that refused.
    #[must_use]
    pub fn by(&self) -> &OperatorRef {
        &self.by
    }

    /// The code.
    #[must_use]
    pub fn refusal_code(&self) -> RefusalCode {
        self.code
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fs_core_code::message_key;

    #[test]
    fn every_code_is_a_distinct_word() {
        let mut words: Vec<String> = RefusalCode::ALL.iter().map(|c| message_key(*c)).collect();
        words.sort();
        words.dedup();
        assert_eq!(words.len(), RefusalCode::ALL.len());
    }

    #[test]
    fn a_refusal_names_who_and_why() {
        let refused = Refused::new(OperatorRef::door(), RefusalCode::RegistryNotReady);
        assert_eq!(refused.by(), &OperatorRef::door());
        assert!(refused.refusal_code().is_unavailable());
        assert!(
            !Refused::new(OperatorRef::door(), RefusalCode::Refused)
                .refusal_code()
                .is_unavailable()
        );
    }
}
