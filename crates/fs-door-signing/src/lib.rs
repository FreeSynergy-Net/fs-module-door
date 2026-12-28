//! `fs-door-signing`: judges the detached OpenPGP signature of a staged file against the pinned keys of the installation.
//!
//! Verifying only: nothing is signed and no key is made here. The release signs with `GnuPG` (the organisation key); this crate is the
//! early user-side refusal and the check for files rpm does not verify. The foreign OpenPGP crate `pgp` is wrapped, pinned exactly,
//! with no default features, and never patched.
//!
//! * [`TrustedKeys`]: the root-owned, read-only key file, read only by [`TrustedKeys::load_system`] (no public way from a text or from a file of
//!   another owner): pinned fingerprints with a [`Role`], a validity window and the public key,
//!   the revoked fingerprints (they win) and the latest time seen (a clock behind it refuses).
//! * [`verify_detached`]: exactly one binary signature packet within 64 KiB, algorithm floor (no MD5, SHA-1, DSA, RSA under 3072 bits),
//!   the key named by the signature's issuer fingerprint and pinned in the file (a subkey only when the subkey itself is pinned), the
//!   signature made inside the key's window, the content read once from the open handle in 64 KiB chunks under a size bound and a
//!   deadline.
//! * [`VerifiedFile`]: the typed proof the next step requires; it holds the same handle that was hashed, its length, the SHA-256 of the hashed bytes
//!   (`digest`) and the fingerprint of the signer.
//! * [`Refused`]: the ONE refusal; the [`Reason`] is for the audit only.
//!
//! Limits, named plainly: the validity window is the SIGNER's claim (the creation time is set by the signer), so only the revoked list stops
//! a key that leaked inside its window, and the clock itself must still be inside the window plus the caller's grace; revoking the primary of a
//! certificate revokes every key of it; `latest-seen` only moves forward and nothing in this crate writes it (a dead clock at 1970 refuses
//! everything, which fails closed); the catch of a panic of the foreign crate needs `panic = "unwind"`, so no binary that links this crate
//! may set `panic = "abort"`, and memory exhaustion and a stack overflow are not caught (the 64 KiB signature and 16 KiB key bounds make them
//! unlikely); and: the signature binds the bytes only (an old validly signed file can be replayed: freshness and version policy
//! belong to the catalog and the installer); an OpenPGP detached signature has no domain tag, so a key for staged files must not sign
//! anything else; the handle is the live file, so a staging folder must be owner-only (a later change of the file by the same user is the
//! same-user limit); a read call that never returns is bounded by the caller.
//!
//! Pattern: Facade over a foreign verifier, a Chain of fail-closed checks, and a typestate proof.

mod bounded;
mod floor;
mod keys;
mod plan;
mod proof;
mod refusal;
mod role;
mod trusted_toml;
mod verify;

#[cfg(test)]
mod tests;

pub use keys::{MAX_KEY_BYTES, MAX_KEY_FILE, MAX_LINES, TrustedKeys};
pub use plan::{KeyPlanVerifier, MAX_PLAN, PlanVerifier, VerifiedPlan};
pub use proof::VerifiedFile;
pub use refusal::{Reason, Refused};
pub use role::Role;
pub use trusted_toml::{FileFacts, read_trusted_toml, read_trusted_toml_with_facts};
pub use verify::{Limits, MAX_CONTENT, MAX_GRACE_SECS, MAX_SIGNATURE, SKEW_MS, verify_detached};
