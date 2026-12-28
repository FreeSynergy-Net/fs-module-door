//! The port that judges the signed plan of an elevated install.
//!
//! Pattern: Port ([`PlanVerifier`]) with one adapter ([`KeyPlanVerifier`]) over [`verify_detached`]; the result is a typestate value
//! ([`VerifiedPlan`]) whose bytes are the bytes that were hashed. The signature binds bytes only, so the plan id IS the digest of the
//! signed bytes (`PlanId::of_plan` of the OS part, the ONE definition: SHA-256 over the domain word, a zero byte and the exact plan bytes; a TOML file whose first key is
//! `format = "fs-install-plan/1"`): a validly signed plan of another install has another digest and cannot be replayed under the id that
//! was asked for. The id is not a field of the file, so no plan can name an id of its own choosing.

use std::io::{Read, Seek};
use std::time::Duration;

use fs_core_os::PlanId;
use fs_core_time::Utc;
use sha2::Digest as _;

use crate::refusal::Reason;
use crate::{Limits, Refused, Role, TrustedKeys, verify_detached};
use fs_core_format_toml::parse_toml;
use fs_core_install_plan::PLAN_FORMAT;

/// The most bytes of a plan.
pub const MAX_PLAN: u64 = 64 * 1024;

/// The time for reading a plan (it is small: this only stops a read that never returns).
const READ_TIME: Duration = Duration::from_secs(5);

/// A plan whose detached signature held and that names the plan id that was asked for. Only a [`PlanVerifier`] of this crate makes one.
/// The bytes are the exact bytes that were hashed (read once, compared with the digest), so the caller parses THESE bytes and never
/// reads the file again.
#[derive(Debug)]
pub struct VerifiedPlan {
    id: PlanId,
    bytes: Vec<u8>,
    fingerprint: String,
}

impl VerifiedPlan {
    /// The plan id the signed bytes name (equal to the one asked for).
    #[must_use]
    pub const fn id(&self) -> PlanId {
        self.id
    }

    /// The verified bytes of the plan (a TOML file whose first key is `format`); the plan's own typed struct reads them.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The fingerprint of the key that signed (lower-case hex).
    #[must_use]
    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }
}

/// Judges the signed plan of one install.
pub trait PlanVerifier {
    /// `plan` is the plan file as the caller opened it through the parts (never by path again), `signature` the detached binary
    /// signature, `id` the plan id the caller was started with.
    ///
    /// # Errors
    /// [`Refused`], the one refusal; the reason is for the audit only.
    fn verify<R: Read + Seek>(
        &self,
        id: &PlanId,
        plan: R,
        signature: &[u8],
        now: Utc,
    ) -> Result<VerifiedPlan, Refused>;
}

/// The verifier over the pinned keys of the installation: a key of the role `plan` must have signed.
#[derive(Debug)]
pub struct KeyPlanVerifier {
    keys: TrustedKeys,
    grace_after_end: Duration,
}

impl KeyPlanVerifier {
    /// A verifier over `keys` (from [`TrustedKeys::load_system`]); `grace_after_end` is data of the caller (zero: the clock itself must
    /// be inside the window of the key).
    #[must_use]
    pub const fn new(keys: TrustedKeys, grace_after_end: Duration) -> Self {
        Self {
            keys,
            grace_after_end,
        }
    }
}

impl PlanVerifier for KeyPlanVerifier {
    fn verify<R: Read + Seek>(
        &self,
        id: &PlanId,
        plan: R,
        signature: &[u8],
        now: Utc,
    ) -> Result<VerifiedPlan, Refused> {
        let limits = Limits {
            content: MAX_PLAN,
            read_time: READ_TIME,
            grace_after_end: self.grace_after_end,
        };
        let verified = verify_detached(plan, signature, &self.keys, Role::Plan, now, limits)?;
        let length =
            usize::try_from(verified.length()).map_err(|_| Refused::because(Reason::PlanTooBig))?;
        if verified.length() > MAX_PLAN {
            return Err(Refused::because(Reason::PlanTooBig));
        }
        let digest = *verified.digest();
        let fingerprint = verified.fingerprint().to_owned();
        let mut reader = verified.into_reader();
        let mut bytes = Vec::with_capacity(length);
        // One more byte than hashed: a file that grew is seen as longer than the hash, never silently cut.
        (&mut reader)
            .take(MAX_PLAN + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| Refused::because(Reason::Read))?;
        let again: [u8; 32] = sha2::Sha256::digest(&bytes).into();
        if bytes.len() != length || again != digest {
            return Err(Refused::because(Reason::PlanChanged));
        }
        if !has_format_first(&bytes) || PlanId::of_plan(&bytes).digest() != id.digest() {
            return Err(Refused::because(Reason::PlanId));
        }
        Ok(VerifiedPlan {
            id: *id,
            bytes,
            fingerprint,
        })
    }
}

/// Whether the verified bytes are TOML text whose first key is `format = "fs-install-plan/1"`; the other keys are the plan's own (the
/// helper reads them with its own typed struct from the same verified bytes).
fn has_format_first(bytes: &[u8]) -> bool {
    std::str::from_utf8(bytes)
        .is_ok_and(|text| parse_toml::<toml::Table>(text, PLAN_FORMAT).is_ok())
}
