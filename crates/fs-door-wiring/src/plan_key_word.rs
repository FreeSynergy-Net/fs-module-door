//! The door word `plan-key.create`: a person makes the plan key of this installation, once.
//!
//! Pattern: Chain of fail-closed checks over ports (the same order as the signing word): (1) who asks: a person acting alone with a
//! person's real input, never an AI, a machine, a run or a delegated stamp; (2) the person confirms the creation on the trusted surface;
//! (3) the key is made through [`PlanKeyFile::create`], which never replaces a key that stands (a second call is refused, rotation is its
//! own later word); (4) the audit gets the fingerprint. The answer is the public part and the fingerprint only; the secret never leaves
//! the key crate. Every refusal is the same value outward ([`SignRefused`]); the reason is for the audit only.

use std::path::{Path, PathBuf};

use fs_core_value::Reference;
use fs_door_plan_key::{PlanKeyError, PlanKeyFile, PlanPublic};
use fs_door_service::{SignAsk, SignRefused};

/// The person confirms that the plan key of this installation is made now (the fingerprint is shown to them AFTER, with the answer, so
/// they can pin it; the prompt names the act, not a value that does not exist yet).
pub trait ConfirmCreation: Send + Sync {
    /// Whether `person` confirms.
    fn confirms(&self, person: &Reference) -> bool;
}

/// Why the word did not make a key (audit only).
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreateReason {
    /// The asker is not a person acting alone with person input.
    NotHuman,
    /// The person did not confirm.
    NotConfirmed,
    /// A plan key stands already.
    Exists,
    /// The key could not be made.
    Failed,
}

/// The audit of the word: one line per key made and per refusal.
pub trait CreateAudit: Send + Sync {
    /// A key was made; the fingerprint is public.
    fn created(&self, person: &Reference, fingerprint: &str);
    /// The word was refused (the reason is for the audit only).
    fn refused(&self, actor: &Reference, reason: CreateReason);
}

/// The word.
pub struct PlanKeyCreate<'a> {
    confirm: &'a dyn ConfirmCreation,
    audit: &'a dyn CreateAudit,
    folder: PathBuf,
}

impl<'a> PlanKeyCreate<'a> {
    /// The word for the private folder `folder` of the door.
    #[must_use]
    pub fn new(
        confirm: &'a dyn ConfirmCreation,
        audit: &'a dyn CreateAudit,
        folder: impl AsRef<Path>,
    ) -> Self {
        Self {
            confirm,
            audit,
            folder: folder.as_ref().to_path_buf(),
        }
    }

    /// Makes the plan key for `ask`.
    ///
    /// # Errors
    /// [`SignRefused`]: always the same value; nothing was made unless the answer is `Ok`.
    pub fn run(&self, ask: &SignAsk) -> Result<PlanPublic, SignRefused> {
        let no = |reason| {
            self.audit.refused(ask.actor(), reason);
            Err(SignRefused)
        };
        if !ask.is_human_alone() {
            return no(CreateReason::NotHuman);
        }
        if !self.confirm.confirms(ask.actor()) {
            return no(CreateReason::NotConfirmed);
        }
        match PlanKeyFile::create(&self.folder) {
            Ok(public) => {
                self.audit.created(ask.actor(), &public.fingerprint);
                Ok(public)
            }
            Err(PlanKeyError::Exists) => no(CreateReason::Exists),
            Err(_) => no(CreateReason::Failed),
        }
    }
}
