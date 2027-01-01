//! The private door key in an owner-only file.
//!
//! Pattern: Guard (the file is opened once without following a link and every question is asked of that open handle). Layout: exactly the
//! 32 bytes of the Ed25519 seed, mode 0600, owned by this user, in a folder that passes the private-folder check.

use std::ffi::OsStr;
use std::fmt;
use std::path::Path;

use ed25519_dalek::{SigningKey, VerifyingKey};
use fs_core_os::{FolderOwner, OsNode, PrivateFolder, Refusal, RefusedReason};
use zeroize::Zeroizing;

const FILE: &str = "door.key";

/// Why the key was not made or read.
#[derive(Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum KeyError {
    /// The folder is not a private folder of this user.
    Folder,
    /// A key exists already (never replaced by `create`).
    Exists,
    /// There is no key file, or it cannot be opened (a link is never followed: one in its place gives this too).
    Missing,
    /// The file is no regular file of this user without group or other rights, or it is not exactly 32 bytes.
    Unsafe,
    /// The system gave no random bytes, or a write failed.
    Io,
}

/// The private folder of the key, judged by the private-folder part of the node of this build.
fn folder(node: &dyn OsNode, dir: &Path) -> Result<PrivateFolder, KeyError> {
    node.private_folder()
        .open_private(dir, &FolderOwner::ThisUser)
        .map_err(|_| KeyError::Folder)
}

/// The private key of the door. It prints nothing and is zeroed when dropped.
pub struct DoorKey(SigningKey);

impl fmt::Debug for DoorKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DoorKey(..)")
    }
}

impl DoorKey {
    /// Makes the key once. It never replaces a key that exists. The seed comes from `fs_os_unix_peer::random`; the file is made by the
    /// key-file part of the node (new, owner-only, no link followed).
    ///
    /// # Errors
    /// [`KeyError`].
    pub fn create(dir: &Path) -> Result<Self, KeyError> {
        Self::create_on(fs_os_unix_peer::this_node(), dir)
    }

    /// The same on a scripted node, for the rows of a test run with the fake cfg.
    ///
    /// # Errors
    /// [`KeyError`].
    #[cfg(fs_os_fake)]
    pub fn create_with_node(node: &dyn OsNode, dir: &Path) -> Result<Self, KeyError> {
        Self::create_on(node, dir)
    }

    fn create_on(node: &dyn OsNode, dir: &Path) -> Result<Self, KeyError> {
        let folder = folder(node, dir)?;
        let mut seed = Zeroizing::new([0_u8; 32]);
        fs_os_unix_peer::random(&mut seed[..]).map_err(|_| KeyError::Io)?;
        node.key_file()
            .write_key(&folder, OsStr::new(FILE), &seed[..])
            .map_err(|refusal| match refusal {
                Refusal::Refused(RefusedReason::AlreadyThere) => KeyError::Exists,
                _ => KeyError::Io,
            })?;
        Ok(Self(SigningKey::from_bytes(&seed)))
    }

    /// Reads the key back, strictly: the key-file part refuses a file that is not a regular file of this user, has another link or
    /// any group or other right, or is a link; and the bytes must be exactly the 32 bytes of the seed.
    ///
    /// # Errors
    /// [`KeyError`].
    pub fn load(dir: &Path) -> Result<Self, KeyError> {
        Self::load_on(fs_os_unix_peer::this_node(), dir)
    }

    /// The same on a scripted node, for the rows of a test run with the fake cfg.
    ///
    /// # Errors
    /// [`KeyError`].
    #[cfg(fs_os_fake)]
    pub fn load_with_node(node: &dyn OsNode, dir: &Path) -> Result<Self, KeyError> {
        Self::load_on(node, dir)
    }

    fn load_on(node: &dyn OsNode, dir: &Path) -> Result<Self, KeyError> {
        let folder = folder(node, dir)?;
        let bytes = Zeroizing::new(
            node.key_file()
                .read_key(&folder, OsStr::new(FILE))
                .map_err(|refusal| match refusal {
                    // The part opens the name without following a link: a missing file and a link in its place both end here.
                    Refusal::Refused(RefusedReason::Gone | RefusedReason::Unlookable) => {
                        KeyError::Missing
                    }
                    Refusal::Refused(
                        RefusedReason::NotOwner
                        | RefusedReason::NotPrivate
                        | RefusedReason::WritableByOthers
                        | RefusedReason::SymbolicLink
                        | RefusedReason::WrongKind
                        | RefusedReason::TooManyLinks
                        | RefusedReason::TooLarge
                        | RefusedReason::NotTrusted,
                    ) => KeyError::Unsafe,
                    _ => KeyError::Io,
                })?,
        );
        let seed = Zeroizing::new(<[u8; 32]>::try_from(&bytes[..]).map_err(|_| KeyError::Unsafe)?);
        Ok(Self(SigningKey::from_bytes(&seed)))
    }

    /// The public key, for the clients.
    #[must_use]
    pub fn public(&self) -> VerifyingKey {
        self.0.verifying_key()
    }

    pub(crate) const fn signing(&self) -> &SigningKey {
        &self.0
    }
}
