//! `Bounded`: a reader that stops at a size bound and at a deadline.
//!
//! Pattern: Decorator over a `Read`: it hands out at most 64 KiB per call, counts what it gave, and refuses the next call after the
//! deadline or after the bound (a stalled read is refused between two chunks; one call that never returns is the caller's handle to
//! bound with a timeout of its own: a limit named in the card).

use std::cell::Cell;
use std::io::{self, Read};
use std::time::Instant;

use sha2::{Digest, Sha256};

use crate::Reason;

/// The size of one chunk.
pub const CHUNK: usize = 64 * 1024;

pub struct Bounded<'a, R> {
    inner: &'a mut R,
    left: u64,
    deadline: Instant,
    pub(crate) given: u64,
    digest: Sha256,
    pub(crate) stopped: &'a Cell<Option<Reason>>,
}

impl<'a, R: Read> Bounded<'a, R> {
    pub fn new(
        inner: &'a mut R,
        limit: u64,
        deadline: Instant,
        stopped: &'a Cell<Option<Reason>>,
    ) -> Self {
        Self {
            inner,
            left: limit,
            deadline,
            given: 0,
            digest: Sha256::new(),
            stopped,
        }
    }
}

impl<R> Bounded<'_, R> {
    /// The SHA-256 of every byte handed out so far.
    pub fn digest(&self) -> [u8; 32] {
        self.digest.clone().finalize().into()
    }
}

impl<R: Read> Read for Bounded<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if Instant::now() >= self.deadline {
            self.stopped.set(Some(Reason::Read));
            return Err(io::Error::new(io::ErrorKind::TimedOut, "deadline"));
        }
        let want = buf.len().min(CHUNK);
        let allowed = u64::try_from(want)
            .unwrap_or(u64::MAX)
            .min(self.left.saturating_add(1));
        let slice = &mut buf[..usize::try_from(allowed).unwrap_or(want)];
        let got = self
            .inner
            .read(slice)
            .inspect_err(|_| self.stopped.set(Some(Reason::Read)))?;
        let got_u64 = u64::try_from(got).unwrap_or(u64::MAX);
        if got_u64 > self.left {
            self.stopped.set(Some(Reason::TooLarge));
            return Err(io::Error::other("too large"));
        }
        self.digest.update(&buf[..got]);
        self.left -= got_u64;
        self.given += got_u64;
        Ok(got)
    }
}
