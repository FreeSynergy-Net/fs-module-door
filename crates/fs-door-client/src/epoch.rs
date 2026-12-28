//! The door-signed epoch event (S6): every change of a right, seat, group or door rule raises ONE rights epoch and the door announces it.
//!
//! Pattern: Value Object (the event is plain data with one canonical form) over Memento (the bytes are what the signature covers).
//! The bytes are `fs-door-epoch/1`: a version byte, the boot id behind a four-byte big-endian length, then the epoch and the issue
//! time (boot milliseconds) as eight big-endian bytes each. A client believes an event only after it verified the signature, the
//! boot and the freshness, exactly like a stamp.

use fs_core_time::{BootId, Ticks};

use crate::{Reason, Refused};

/// The domain tag a signer puts before the bytes, so an epoch signature can never be read as a stamp signature or the reverse.
pub const EPOCH_DOMAIN_TAG: &str = "fs-door-epoch/1";

const VERSION: u8 = 1;

/// The newest rights epoch a client heard and the issue time of the event that carried it (S6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EpochView {
    /// The epoch.
    pub epoch: u64,
    /// When the door issued the event, on the boot-time counter.
    pub heard: Ticks,
}

/// An epoch event as it came on the wire: the canonical bytes and the Ed25519 signature over `EPOCH_DOMAIN_TAG` and those bytes.
#[derive(Clone, Debug)]
pub struct SignedEpoch {
    /// The canonical bytes `fs-door-epoch/1`.
    pub bytes: Vec<u8>,
    /// The 64 signature bytes.
    pub signature: [u8; 64],
}

/// The canonical bytes of an epoch event (the door service signs these; a client reads them back with the same layout).
///
/// # Errors
/// `None` when the issue time is not whole milliseconds that fit 64 bits.
#[must_use]
pub fn epoch_bytes(boot: &BootId, epoch: u64, issued: Ticks) -> Option<Vec<u8>> {
    let text = boot.as_str().as_bytes();
    let elapsed = issued.elapsed();
    if !elapsed.subsec_nanos().is_multiple_of(1_000_000) {
        return None;
    }
    let millis = u64::try_from(elapsed.as_millis()).ok()?;
    let mut out = vec![VERSION];
    out.extend_from_slice(&u32::try_from(text.len()).ok()?.to_be_bytes());
    out.extend_from_slice(text);
    out.extend_from_slice(&epoch.to_be_bytes());
    out.extend_from_slice(&millis.to_be_bytes());
    Some(out)
}

/// Reads the canonical bytes strictly: another version, a bad boot id, a short or a long buffer is refused.
pub(crate) fn read(bytes: &[u8]) -> Result<(BootId, u64, Ticks), Refused> {
    let no = || Refused::because(Reason::Unreadable);
    let (version, rest) = bytes.split_first().ok_or_else(no)?;
    if *version != VERSION {
        return Err(no());
    }
    let (length, rest) = rest.split_first_chunk::<4>().ok_or_else(no)?;
    let length = usize::try_from(u32::from_be_bytes(*length)).map_err(|_| no())?;
    if rest.len() != length.checked_add(16).ok_or_else(no)? {
        return Err(no());
    }
    let (text, numbers) = rest.split_at(length);
    let boot = BootId::parse(std::str::from_utf8(text).map_err(|_| no())?).map_err(|_| no())?;
    let (epoch, issued) = numbers.split_at(8);
    let epoch = u64::from_be_bytes(epoch.try_into().map_err(|_| no())?);
    let issued = u64::from_be_bytes(issued.try_into().map_err(|_| no())?);
    Ok((
        boot,
        epoch,
        Ticks::since_boot(std::time::Duration::from_millis(issued)),
    ))
}
