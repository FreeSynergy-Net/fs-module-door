//! The door places the signed plan where the install helper reads it: `<id>.toml` and `<id>.sig` in one private folder.
//!
//! Pattern: Adapter over the key-file part of the node (new file, mode 0600, never overwritten, atomic final name) behind a Chain of
//! fail-closed steps ([`SignAndPlace`]): the door signs (the signing word of the door service), proves its OWN signature with the same
//! verifier the helper uses, and only then writes the plan and, last, the signature. A pair is complete only when the `.sig` stands, so a
//! helper that finds a plan without a signature finds nothing. The id is the content address of the bytes, so placing the same plan twice is
//! the same two files (an equal file is accepted, a different one under the same name is refused).

use std::ffi::OsStr;
use std::io::Cursor;
use std::path::Path;

use fs_core_os::{FolderOwner, OsNode, PlanId, PrivateFolder, Refusal, RefusedReason};
use fs_core_time::Utc;
use fs_door_service::{PlanSigner, SignAsk, SignRefused};
use fs_door_signing::{KeyPlanVerifier, PlanVerifier as _};
use std::time::Duration;

/// Why nothing was placed (one value; the cause is for the log of the caller).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaceRefused;

/// The private folder the pairs go to.
pub struct PlanPlacer<'n> {
    node: &'n dyn OsNode,
    folder: PrivateFolder,
}

impl<'n> PlanPlacer<'n> {
    /// The placer for the folder `dir`, judged by the private-folder part of `node`.
    ///
    /// # Errors
    /// [`PlaceRefused`] when `dir` is not a private folder of this user.
    pub fn open(node: &'n dyn OsNode, dir: &Path) -> Result<Self, PlaceRefused> {
        let folder = node
            .private_folder()
            .open_private(dir, &FolderOwner::ThisUser)
            .map_err(|_| PlaceRefused)?;
        Ok(Self { node, folder })
    }

    /// Writes `<id>.toml`, then `<id>.sig`.
    ///
    /// # Errors
    /// [`PlaceRefused`]; a file that stands already is accepted only when its bytes are equal.
    pub fn place(&self, id: &PlanId, plan: &[u8], signature: &[u8]) -> Result<(), PlaceRefused> {
        let stem = id.to_hex();
        self.put(&format!("{stem}.toml"), plan)?;
        self.put(&format!("{stem}.sig"), signature)
    }

    fn put(&self, name: &str, bytes: &[u8]) -> Result<(), PlaceRefused> {
        let name = OsStr::new(name);
        match self.node.key_file().write_key(&self.folder, name, bytes) {
            Ok(()) => Ok(()),
            Err(Refusal::Refused(RefusedReason::AlreadyThere)) => {
                let there = self
                    .node
                    .key_file()
                    .read_key(&self.folder, name)
                    .map_err(|_| PlaceRefused)?;
                (there == bytes).then_some(()).ok_or(PlaceRefused)
            }
            Err(_) => Err(PlaceRefused),
        }
    }
}

/// Sign, prove, place.
pub struct SignAndPlace<'a, 'n> {
    signer: &'a PlanSigner<'a>,
    verifier: &'a KeyPlanVerifier,
    placer: &'a PlanPlacer<'n>,
}

impl<'a, 'n> SignAndPlace<'a, 'n> {
    /// The three parts: the signing word, the verifier of the helper (over the pinned keys) and the placer.
    #[must_use]
    pub const fn new(
        signer: &'a PlanSigner<'a>,
        verifier: &'a KeyPlanVerifier,
        placer: &'a PlanPlacer<'n>,
    ) -> Self {
        Self {
            signer,
            verifier,
            placer,
        }
    }

    /// Signs `plan` for `ask` and places the pair; the id is `PlanId::of_plan(plan)`, computed here, never given by the writer.
    ///
    /// # Errors
    /// [`SignRefused`]: always the one value (the signing word, the self-check and the placing all give it); nothing is placed unless
    /// the door's own signature passed the helper's verifier.
    pub fn run(
        &self,
        ask: &SignAsk,
        plan: &[u8],
        monotonic: Duration,
        now: Utc,
    ) -> Result<PlanId, SignRefused> {
        let signed = self.signer.sign(ask, plan, monotonic)?;
        self.verifier
            .verify(&signed.id, Cursor::new(plan), &signed.signature, now)
            .map_err(|_| SignRefused)?;
        self.placer
            .place(&signed.id, plan, &signed.signature)
            .map_err(|_| SignRefused)?;
        Ok(signed.id)
    }
}
