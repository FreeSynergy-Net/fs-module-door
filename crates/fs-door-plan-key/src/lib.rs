//! The plan key of the door: the one key that signs an install plan, and nothing else.
//!
//! Pattern: Adapter of the port [`PlanKey`] of the door service over a foreign OpenPGP crate (`pgp`, one workspace line shared with the
//! verifier, wrapped and never forked), behind a Guard (the secret file is made and read only through the key-file part of the node, in
//! the private folder of the door).
//!
//! Shape, named once: an OpenPGP v4 certificate with ONE primary key, Ed25519, that may certify and sign and has no subkey; a detached
//! binary signature (type 0x00) with SHA-256 whose hashed subpackets are only what the foreign crate writes by default (creation time and
//! issuer); no passphrase on the file (the same-user limit of `door.key`; a later card wraps it with the vault). The public part and the
//! fingerprint are the only things this crate ever hands out; the secret key is never printed, never in an error and never in an answer.
//!
//! * [`PlanKeyFile::create`] makes the key ONCE (an existing file is never replaced: no silent rotation) and returns the public part.
//! * [`PlanKeyFile::load`] reads it back strictly and refuses a key whose public part equals the stamp key of the door (two keys, two jobs).
//! * `PlanKeyFile` is a [`PlanKey`]: `sign(bytes)` is the detached signature over exactly these bytes.
//!
//! The key file is made in the private folder of the door, which only the unix parts of the node know: other systems build an empty crate.
//!
//! The public part is pinned by a person or root in the root-owned trusted-keys file with the role `plan`; the door never writes that file.

#![deny(missing_docs)]
#![warn(clippy::pedantic)]

#[cfg(unix)]
mod file;

#[cfg(unix)]
pub use file::{PlanKeyError, PlanKeyFile, PlanPublic};
