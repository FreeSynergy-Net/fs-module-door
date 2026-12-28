//! `verify_detached`: judge one detached OpenPGP signature of a staged file against the pinned keys.
//!
//! Pattern: Chain of checks that fail closed (each step refuses with the one [`Refused`]); a Facade over the foreign crate, which is
//! only called inside `catch_unwind`, so a parser fault or a panic of the foreign crate is a refusal and never a trust.

use std::cell::Cell;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{Duration, Instant};

use fs_core_time::Utc;
use pgp::composed::{Deserializable, SignedPublicKey};
use pgp::packet::{Packet, PacketParser, Signature, SignatureType, SignatureVersion};
use pgp::types::{KeyDetails, VerifyingKey};

use crate::bounded::Bounded;
use crate::floor::{hash_ok, key_ok};
use crate::keys::Entry;
use crate::{Reason, Refused, Role, TrustedKeys, VerifiedFile};

/// The largest signature read, in bytes.
pub const MAX_SIGNATURE: usize = 64 * 1024;
/// The compiled ceiling of the content, in bytes (2 GiB). The limit of a call is data under it.
pub const MAX_CONTENT: u64 = 2 * 1024 * 1024 * 1024;
/// The compiled ceiling of the grace after the end of a key's window, in seconds (7 days): a larger value of a caller is cut to it, so a
/// huge grace cannot turn the check of the clock off.
pub const MAX_GRACE_SECS: u64 = 7 * 24 * 60 * 60;
/// How far a signature may be dated ahead of the clock, in milliseconds.
pub const SKEW_MS: i64 = 5 * 60 * 1000;

/// What a call may use: the content bound (at most [`MAX_CONTENT`]) and the time the read may take.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// The most bytes of content.
    pub content: u64,
    /// The time for the whole read.
    pub read_time: Duration,
    /// How long after the end of a key's window the clock may still be accepted for a file the key signed inside its window (data of the
    /// caller; zero means the clock itself must be inside the window).
    pub grace_after_end: Duration,
}

fn refuse(reason: Reason) -> Refused {
    Refused::because(reason)
}

fn lower_hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

/// Exactly one signature packet and nothing else.
fn one_signature(bytes: &[u8]) -> Result<Signature, Refused> {
    if bytes.is_empty() || bytes.len() > MAX_SIGNATURE {
        return Err(refuse(Reason::SignatureShape));
    }
    let mut packets = PacketParser::new(Cursor::new(bytes));
    let first = packets
        .next()
        .ok_or_else(|| refuse(Reason::SignatureShape))?
        .map_err(|_| refuse(Reason::Parser))?;
    if packets.next().is_some() {
        return Err(refuse(Reason::SignatureShape));
    }
    match first {
        Packet::Signature(signature) => Ok(signature),
        _ => Err(refuse(Reason::SignatureShape)),
    }
}

/// The entry whose fingerprint made the signature (the issuer fingerprints of the signature name it; there is no guessing by key id).
fn entry_of<'k>(signature: &Signature, keys: &'k TrustedKeys) -> Result<&'k Entry, Refused> {
    let issuers: Vec<String> = signature
        .issuer_fingerprint()
        .iter()
        .map(|print| lower_hex(print.as_bytes()))
        .collect();
    let entry = keys
        .entries
        .iter()
        .find(|entry| issuers.contains(&entry.fingerprint))
        .ok_or_else(|| refuse(Reason::UnknownKey))?;
    if keys.revoked.contains(&entry.fingerprint) {
        return Err(refuse(Reason::Revoked));
    }
    Ok(entry)
}

/// Checks that need only the signature and the entry: kind, hash floor, critical subpackets, window.
fn judge_signature(
    signature: &Signature,
    entry: &Entry,
    role: Role,
    now: Utc,
    grace: Duration,
) -> Result<(), Refused> {
    // Version 4 and 6 only: a version 3 signature has no hashed subpackets, so its creation time is not signed data.
    if !matches!(
        signature.version(),
        SignatureVersion::V4 | SignatureVersion::V6
    ) {
        return Err(refuse(Reason::SignatureKind));
    }
    if signature.typ() != Some(SignatureType::Binary) {
        return Err(refuse(Reason::SignatureKind));
    }
    let config = signature
        .config()
        .ok_or_else(|| refuse(Reason::SignatureKind))?;
    if config
        .hashed_subpackets()
        .any(|sub| sub.is_critical && is_unknown(&sub.data))
    {
        return Err(refuse(Reason::SignatureKind));
    }
    if !signature.hash_alg().is_some_and(hash_ok) {
        return Err(refuse(Reason::Floor));
    }
    if entry.role != role {
        return Err(refuse(Reason::Role));
    }
    let created = signature
        .created()
        .ok_or_else(|| refuse(Reason::Window))?
        .as_secs();
    let created_ms = i64::from(created) * 1000;
    let after_end = entry.not_after.is_some_and(|end| created_ms > end);
    // The clock must still be inside the window (plus the grace of the caller): a key that leaked after its end cannot sign a back-dated
    // file, because the creation time is the signer's claim; only the revoked list stops a key that leaked inside its window.
    let grace_ms = i64::try_from(grace.min(Duration::from_secs(MAX_GRACE_SECS)).as_millis())
        .unwrap_or(i64::MAX);
    let clock_late = entry
        .not_after
        .is_some_and(|end| now.millis() > end.saturating_add(grace_ms));
    // A signature that carries an expiration has ended when its creation plus the duration lies before the clock.
    let signature_ended = signature
        .signature_expiration_time()
        .and_then(pgp::types::ExpirationDuration::as_secs)
        .is_some_and(|seconds| created_ms.saturating_add(i64::from(seconds) * 1000) < now.millis());
    if signature_ended
        || clock_late
        || created_ms < entry.not_before
        || after_end
        || created_ms > now.millis().saturating_add(SKEW_MS)
    {
        return Err(refuse(Reason::Window));
    }
    Ok(())
}

fn is_unknown(data: &pgp::packet::SubpacketData) -> bool {
    matches!(
        data,
        pgp::packet::SubpacketData::Experimental(..) | pgp::packet::SubpacketData::Other(..)
    )
}

fn check<K: VerifyingKey, R: Read>(
    signature: &Signature,
    key: &K,
    reader: &mut R,
) -> Result<(), Refused> {
    signature
        .verify(key, reader)
        .map_err(|_| refuse(Reason::Signature))
}

/// Runs `verify` with the key whose fingerprint the entry pins (the primary or exactly that subkey, never a subkey because its primary is
/// listed), reading the content through `reader`.
fn verify_with<R: Read>(
    signature: &Signature,
    entry: &Entry,
    revoked: &[String],
    reader: &mut R,
) -> Result<(), Refused> {
    let cert = SignedPublicKey::from_bytes(Cursor::new(entry.key.as_slice()))
        .map_err(|_| refuse(Reason::KeyFile))?;
    let pinned = |print: &pgp::types::Fingerprint| lower_hex(print.as_bytes()) == entry.fingerprint;
    // Revoking the PRIMARY of a certificate revokes every key of it, whichever one is pinned (the normal way to revoke a compromised key).
    if revoked.contains(&lower_hex(cert.primary_key.fingerprint().as_bytes())) {
        return Err(refuse(Reason::Revoked));
    }
    if pinned(&cert.primary_key.fingerprint()) {
        if !key_ok(&cert.primary_key) {
            return Err(refuse(Reason::Floor));
        }
        return check(signature, &cert.primary_key, reader);
    }
    for sub in &cert.public_subkeys {
        if pinned(&sub.key.fingerprint()) {
            if !key_ok(&sub.key) {
                return Err(refuse(Reason::Floor));
            }
            return check(signature, &sub.key, reader);
        }
    }
    Err(refuse(Reason::UnknownKey))
}

/// Verifies the detached signature `signature` over the content of `file`, for a key of `role`.
///
/// The content is read once from the open handle in chunks of 64 KiB, up to `limits`; on success the handle is put back at its start and
/// handed on inside the proof. Any failure, including a panic of the foreign crate, is the one [`Refused`].
///
/// # Errors
/// [`Refused`]; the reason for the audit is in [`Refused::audit_reason`].
pub fn verify_detached<R: Read + Seek>(
    mut file: R,
    signature: &[u8],
    keys: &TrustedKeys,
    role: Role,
    now: Utc,
    limits: Limits,
) -> Result<VerifiedFile<R>, Refused> {
    if keys.entries.is_empty() {
        return Err(refuse(Reason::NoKeys));
    }
    if !keys.clock_ok(now) {
        return Err(refuse(Reason::ClockBehind));
    }
    let content_limit = limits.content.min(MAX_CONTENT);
    let stopped = Cell::new(None);
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        let signature = one_signature(signature)?;
        let entry = entry_of(&signature, keys)?;
        judge_signature(&signature, entry, role, now, limits.grace_after_end)?;
        let mut bounded = Bounded::new(
            &mut file,
            content_limit,
            Instant::now() + limits.read_time,
            &stopped,
        );
        verify_with(&signature, entry, &keys.revoked, &mut bounded)?;
        Ok::<_, Refused>((entry.fingerprint.clone(), bounded.given, bounded.digest()))
    }));
    let (fingerprint, length, digest) = match outcome {
        Err(_) => return Err(refuse(Reason::Panic)),
        Ok(Err(refused)) => {
            return Err(stopped.get().map_or(refused, refuse));
        }
        Ok(Ok(done)) => done,
    };
    file.seek(SeekFrom::Start(0))
        .map_err(|_| refuse(Reason::Read))?;
    Ok(VerifiedFile::new(file, length, digest, fingerprint, role))
}
