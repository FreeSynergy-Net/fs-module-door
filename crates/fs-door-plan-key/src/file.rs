//! The key file of the door plan key: make once, read strictly, sign (the module behind the crate documentation).
//!
//! Pattern: Adapter and Guard, as the crate documentation names them.

use std::ffi::OsStr;
use std::fmt;
use std::io::Cursor;
use std::path::Path;

use fs_core_os::{FolderOwner, OsNode, PrivateFolder, Refusal, RefusedReason};
use fs_door_service::{KeyUnavailable, PlanKey};
use pgp::composed::{
    Deserializable as _, DetachedSignature, KeyType, SecretKeyParamsBuilder, SignedPublicKey,
    SignedSecretKey,
};
use pgp::crypto::hash::HashAlgorithm;
use pgp::crypto::public_key::PublicKeyAlgorithm;
use pgp::ser::Serialize as _;
use pgp::types::{KeyDetails as _, KeyVersion, Password};
use zeroize::Zeroizing;

/// The name of the secret key file in the private folder of the door.
const FILE: &str = "plan.key";

/// The user id the certificate carries (a v4 certificate needs one; it names nothing of a person).
const USER_ID: &str = "FreeSynergy door plan key";

/// Why the key was not made or read (no text of the key is ever in it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PlanKeyError {
    /// The folder is not a private folder of this user.
    Folder,
    /// A plan key exists already (never replaced).
    Exists,
    /// There is no key file.
    Missing,
    /// The file is loose, not a regular file of this user, or does not read as the one shape.
    Unsafe,
    /// The plan key has the same public part as the stamp key of the door.
    SameAsStampKey,
    /// The system gave no randomness, a write failed, or the foreign crate refused.
    Failed,
}

/// The public part of a plan key: what a person or root pins in the trusted-keys file, and what the person confirms.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanPublic {
    /// The fingerprint, lower-case hex.
    pub fingerprint: String,
    /// The public certificate as binary OpenPGP bytes.
    pub certificate: Vec<u8>,
}

/// The plan key, loaded. It prints nothing and drops its secret bytes through the foreign crate's own drop (named plainly: the foreign key
/// type does not promise zeroing of every copy; the file bytes read here are zeroed).
pub struct PlanKeyFile {
    key: SignedSecretKey,
}

impl fmt::Debug for PlanKeyFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PlanKeyFile(..)")
    }
}

fn folder(node: &dyn OsNode, dir: &Path) -> Result<PrivateFolder, PlanKeyError> {
    node.private_folder()
        .open_private(dir, &FolderOwner::ThisUser)
        .map_err(|_| PlanKeyError::Folder)
}

impl PlanKeyFile {
    /// Makes the plan key once, in the private folder `dir` of the door, and returns its public part.
    ///
    /// # Errors
    /// [`PlanKeyError`]; [`PlanKeyError::Exists`] when a key stands (nothing is replaced).
    pub fn create(dir: &Path) -> Result<PlanPublic, PlanKeyError> {
        Self::create_on(fs_os_unix_peer::this_node(), dir)
    }

    /// The same on a scripted node, for the rows of a test run with the fake cfg.
    ///
    /// # Errors
    /// [`PlanKeyError`].
    #[cfg(fs_os_fake)]
    pub fn create_with_node(node: &dyn OsNode, dir: &Path) -> Result<PlanPublic, PlanKeyError> {
        Self::create_on(node, dir)
    }

    fn create_on(node: &dyn OsNode, dir: &Path) -> Result<PlanPublic, PlanKeyError> {
        let folder = folder(node, dir)?;
        let mut params = SecretKeyParamsBuilder::default();
        params
            .key_type(KeyType::Ed25519)
            .can_certify(true)
            .can_sign(true)
            .primary_user_id(USER_ID.into());
        let params = params.build().map_err(|_| PlanKeyError::Failed)?;
        let key = params
            .generate(&mut rand::rng())
            .map_err(|_| PlanKeyError::Failed)?;
        let mut bytes = Zeroizing::new(Vec::new());
        key.to_writer(&mut *bytes)
            .map_err(|_| PlanKeyError::Failed)?;
        node.key_file()
            .write_key(&folder, OsStr::new(FILE), &bytes)
            .map_err(|refusal| match refusal {
                Refusal::Refused(RefusedReason::AlreadyThere) => PlanKeyError::Exists,
                _ => PlanKeyError::Failed,
            })?;
        public_of(&key)
    }

    /// Reads the key back, strictly (the key-file part refuses a loose file or a link), and refuses it when its public part equals
    /// `stamp_public` (the 32 bytes of the Ed25519 stamp key of the door).
    ///
    /// # Errors
    /// [`PlanKeyError`].
    pub fn load(dir: &Path, stamp_public: &[u8; 32]) -> Result<Self, PlanKeyError> {
        Self::load_on(fs_os_unix_peer::this_node(), dir, stamp_public)
    }

    /// The same on a scripted node, for the rows of a test run with the fake cfg.
    ///
    /// # Errors
    /// [`PlanKeyError`].
    #[cfg(fs_os_fake)]
    pub fn load_with_node(
        node: &dyn OsNode,
        dir: &Path,
        stamp_public: &[u8; 32],
    ) -> Result<Self, PlanKeyError> {
        Self::load_on(node, dir, stamp_public)
    }

    fn load_on(
        node: &dyn OsNode,
        dir: &Path,
        stamp_public: &[u8; 32],
    ) -> Result<Self, PlanKeyError> {
        let folder = folder(node, dir)?;
        let bytes = Zeroizing::new(
            node.key_file()
                .read_key(&folder, OsStr::new(FILE))
                .map_err(|refusal| match refusal {
                    Refusal::Refused(RefusedReason::Gone | RefusedReason::Unlookable) => {
                        PlanKeyError::Missing
                    }
                    Refusal::Refused(_) => PlanKeyError::Unsafe,
                    _ => PlanKeyError::Failed,
                })?,
        );
        let key = SignedSecretKey::from_bytes(Cursor::new(&bytes[..]))
            .map_err(|_| PlanKeyError::Unsafe)?;
        if !has_the_one_shape(&key) {
            return Err(PlanKeyError::Unsafe);
        }
        let mut public = Vec::new();
        key.primary_key
            .public_key()
            .public_params()
            .to_writer(&mut public)
            .map_err(|_| PlanKeyError::Unsafe)?;
        if public.windows(32).any(|window| window == stamp_public) {
            return Err(PlanKeyError::SameAsStampKey);
        }
        Ok(Self { key })
    }

    /// The public part of the loaded key.
    ///
    /// # Errors
    /// [`PlanKeyError::Failed`] when the certificate does not serialise.
    pub fn public(&self) -> Result<PlanPublic, PlanKeyError> {
        public_of(&self.key)
    }
}

/// The ONE shape of a plan key: a v4 primary key of Ed25519, with no subkey, no passphrase, a self-signature that verifies and says the
/// key may sign. Anything else the file parses to (RSA, another curve, a subkey, a locked key, a key whose binding does not verify) is refused
/// at load, so a file swapped for another valid key of the same owner cannot become the plan key.
fn has_the_one_shape(key: &SignedSecretKey) -> bool {
    let primary = &key.primary_key;
    primary.version() == KeyVersion::V4
        && matches!(
            primary.algorithm(),
            PublicKeyAlgorithm::Ed25519 | PublicKeyAlgorithm::EdDSALegacy
        )
        && key.public_subkeys.is_empty()
        && key.secret_subkeys.is_empty()
        && !primary.secret_params().is_encrypted()
        && key.verify_bindings().is_ok()
        && key
            .details
            .users
            .iter()
            .flat_map(|user| user.signatures.iter())
            .any(|signature| signature.key_flags().sign())
}

fn public_of(key: &SignedSecretKey) -> Result<PlanPublic, PlanKeyError> {
    let public = SignedPublicKey::from(key.clone());
    let mut certificate = Vec::new();
    public
        .to_writer(&mut certificate)
        .map_err(|_| PlanKeyError::Failed)?;
    let digits = b"0123456789abcdef";
    let mut fingerprint = String::new();
    for byte in key.fingerprint().as_bytes() {
        fingerprint.push(char::from(digits[usize::from(byte >> 4)]));
        fingerprint.push(char::from(digits[usize::from(byte & 0x0f)]));
    }
    Ok(PlanPublic {
        fingerprint,
        certificate,
    })
}

impl PlanKey for PlanKeyFile {
    fn sign(&self, bytes: &[u8]) -> Result<Vec<u8>, KeyUnavailable> {
        let signature = DetachedSignature::sign_binary_data(
            &mut rand::rng(),
            &self.key.primary_key,
            &Password::empty(),
            HashAlgorithm::Sha256,
            Cursor::new(bytes),
        )
        .map_err(|_| KeyUnavailable)?;
        let mut out = Vec::new();
        signature.to_writer(&mut out).map_err(|_| KeyUnavailable)?;
        Ok(out)
    }
}
