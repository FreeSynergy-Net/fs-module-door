//! A signed plan for the rows of the install helper: the REAL plan key, the REAL signing chain and the REAL verifier, with a person who
//! approves, so a caller does not rebuild that set-up.
//!
//! Pattern: Object mother (test support). Only under the cfg `fs_os_fake` (the pinned keys come from a text, which exists only there).
//! The pair stands in a private folder as the door places it: `<id>.toml` and `<id>.sig`; `trusted_keys_text` is the text of the pin with the
//! role `plan` for the public part of the key that signed.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use fs_core_os::PlanId;
use fs_core_time::Utc;
use fs_core_value::Reference;
use fs_door_plan_key::PlanKeyFile;
use fs_door_service::{
    Approval, KeyUnavailable, PlanKey, PlanSigner, PlanView, SignAsk, SignAudit, SignReason,
};
use fs_door_signing::{KeyPlanVerifier, TrustedKeys};
use fs_door_wiring::{InstalledPlanReader, PlanPlacer, SignAndPlace};
use std::os::unix::fs::PermissionsExt as _;
use tempfile::TempDir;

use crate::TestDoor;

/// A plan the door signed and placed.
pub struct SignedPair {
    /// The plan id: the content address of the plan bytes.
    pub id: PlanId,
    /// The bytes of `<id>.toml`, as placed.
    pub plan_file: Vec<u8>,
    /// The bytes of `<id>.sig`, as placed (a detached binary OpenPGP signature).
    pub signature: Vec<u8>,
    /// The text of a trusted-keys file that pins the signing key for the role `plan` (`TrustedKeys::from_text_for_kit` reads it).
    pub trusted_keys_text: String,
    /// The private folder that holds `<id>.toml` and `<id>.sig`. It is removed when this value is dropped.
    pub dir: TempDir,
}

struct Yes;
impl Approval for Yes {
    fn approves(&self, _: &Reference, _: &PlanId, _: &PlanView) -> bool {
        true
    }
}

struct Quiet;
impl SignAudit for Quiet {
    fn signed(&self, _: &Reference, _: &PlanId, _: &PlanView) {}
    fn refused(&self, _: &Reference, _: SignReason) {}
}

/// Lends the loaded key to the signing word.
struct Lent<'a>(&'a PlanKeyFile);
impl PlanKey for Lent<'_> {
    fn sign(&self, bytes: &[u8]) -> Result<Vec<u8>, KeyUnavailable> {
        self.0.sign(bytes)
    }
}

fn private_dir() -> Result<TempDir, String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700))
        .map_err(|e| e.to_string())?;
    Ok(dir)
}

fn hex(bytes: &[u8]) -> String {
    let digits = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push(char::from(digits[usize::from(byte >> 4)]));
        text.push(char::from(digits[usize::from(byte & 0x0f)]));
    }
    text
}

/// Makes a plan key, lets a person approve `plan_bytes` through the real signing chain, checks the door's own signature with the helper's
/// verifier and places the pair.
///
/// # Errors
/// A text naming what failed (the plan does not read as an install plan, the key, the signing or the placing).
pub fn signed_pair(plan_bytes: &[u8]) -> Result<SignedPair, String> {
    let key_dir = private_dir()?;
    let public = PlanKeyFile::create(key_dir.path()).map_err(|e| format!("{e:?}"))?;
    let key = PlanKeyFile::load(key_dir.path(), &[1; 32]).map_err(|e| format!("{e:?}"))?;
    let trusted_keys_text = format!(
        "fs-signing-keys/1\nkey plan {} 0 - {}\n",
        public.fingerprint,
        hex(&public.certificate)
    );
    let verifier = KeyPlanVerifier::new(
        TrustedKeys::from_text_for_kit(&trusted_keys_text).map_err(|_| "pinned keys".to_owned())?,
        Duration::ZERO,
    );
    let door_dir = private_dir()?;
    let door = TestDoor::new(door_dir.path(), "host-x")?;
    door.open_writes()?;
    let stamp = door.stamp_for("person:a")?;
    let call = door
        .client()
        .verify(&TestDoor::facts(), Some(&stamp))
        .map_err(|_| "the stamp of the person".to_owned())?;
    let ask = SignAsk::from_verified(&call, true);
    let lent = Lent(&key);
    let signer = PlanSigner::new(
        &InstalledPlanReader,
        &Yes,
        &lent,
        &Quiet,
        Duration::from_secs(60),
        5,
    );
    let dir = private_dir()?;
    let placer = PlanPlacer::open(fs_os_unix_peer::this_node(), dir.path())
        .map_err(|_| "the folder".to_owned())?;
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_millis();
    let now = Utc::from_millis(i64::try_from(millis).map_err(|e| e.to_string())?);
    let id = SignAndPlace::new(&signer, &verifier, &placer)
        .run(&ask, plan_bytes, Duration::from_secs(1), now)
        .map_err(|_| "the signing chain refused".to_owned())?;
    let stem = id.to_hex();
    let plan_file =
        std::fs::read(dir.path().join(format!("{stem}.toml"))).map_err(|e| e.to_string())?;
    let signature =
        std::fs::read(dir.path().join(format!("{stem}.sig"))).map_err(|e| e.to_string())?;
    Ok(SignedPair {
        id,
        plan_file,
        signature,
        trusted_keys_text,
        dir,
    })
}
