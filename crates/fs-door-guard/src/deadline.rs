//! The hard stop around the chain: a real deadline for the whole judging step.
//!
//! Pattern: Decorator over [`Chain`] with a Bulkhead. The chain measures a module operator's time bound only after it returned, so an
//! operator that never returns would stall the door. [`Deadline::judge`] runs the chain on a worker thread and waits at most the ceiling;
//! a step that is not done by then is a refusal (`ModuleTimedOut`, by the door) and the caller is free at once. The worker may still be
//! running. EVERY live worker (in flight or past its deadline) holds one of at most `max_live` slots, reserved BEFORE the thread is started
//! by a compare loop; when no slot is free the step is refused WITHOUT starting a thread. So the number of threads never passes the bound,
//! however many callers come at once, and a hanging operator is not retried in a hot loop. The worker gives its slot back in a drop guard,
//! also when it panics.
//!
//! Named limit: a thread cannot be killed from outside. A stuck worker keeps its stack until its operator returns; the bound on stuck
//! workers is the bound on that cost. An operator that never returns keeps a slot for the life of the process: the door's wiring must
//! restart the host of such a module (card).

use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use crate::{
    ActorFacts, Chain, GuardRegistry, HighWaterMark, OperatorRef, Passed, RefusalCode, Refused,
    Stopwatch, Target,
};

/// The longest deadline of one step: it must cover every operator of the chain, each within its own bound (at most two seconds).
pub const DEADLINE_CEILING: Duration = Duration::from_secs(10);
/// The most workers (in flight or stuck) that may live at once; past it the door refuses without starting one.
pub const MAX_LIVE_DEFAULT: usize = 4;

const RUNNING: u8 = 0;
const DONE: u8 = 1;
const LATE: u8 = 2;

/// Pattern: Decorator - the chain with a hard deadline.
pub struct Deadline {
    chain: Arc<Chain>,
    ceiling: Duration,
    max_live: usize,
    live: Arc<AtomicUsize>,
    stuck: Arc<AtomicUsize>,
}

/// Pattern: RAII guard - the slot of one worker; dropped when the worker ends, also by a panic.
struct Slot {
    live: Arc<AtomicUsize>,
    stuck: Arc<AtomicUsize>,
    state: Arc<AtomicU8>,
}

impl Drop for Slot {
    fn drop(&mut self) {
        if self.state.load(Ordering::SeqCst) == LATE {
            self.stuck.fetch_sub(1, Ordering::SeqCst);
        }
        self.live.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Deadline {
    /// The chain with a `ceiling` for one step (data; at least one millisecond and at most [`DEADLINE_CEILING`]; a value outside is
    /// refused, never clamped) and the default bound on stuck workers.
    ///
    ///
    /// `None` when `ceiling` is out of range.
    #[must_use]
    pub fn new(chain: Arc<Chain>, ceiling: Duration) -> Option<Self> {
        Self::with_max_live(chain, ceiling, MAX_LIVE_DEFAULT)
    }

    /// As [`Deadline::new`] with a bound on live workers (at least one).
    #[must_use]
    pub fn with_max_live(chain: Arc<Chain>, ceiling: Duration, max_live: usize) -> Option<Self> {
        let in_range = ceiling >= Duration::from_millis(1) && ceiling <= DEADLINE_CEILING;
        (in_range && max_live >= 1).then(|| Self {
            chain,
            ceiling,
            max_live,
            live: Arc::new(AtomicUsize::new(0)),
            stuck: Arc::new(AtomicUsize::new(0)),
        })
    }

    /// How many workers are past their deadline and still running.
    #[must_use]
    pub fn stuck(&self) -> usize {
        self.stuck.load(Ordering::SeqCst)
    }

    /// How many workers live now (in flight or stuck): never more than the bound.
    #[must_use]
    pub fn live(&self) -> usize {
        self.live.load(Ordering::SeqCst)
    }

    /// Reserve one slot, or `false` when the bound is reached (one atomic step, so no caller can pass the bound).
    fn reserve(&self) -> bool {
        let mut live = self.live.load(Ordering::SeqCst);
        loop {
            if live >= self.max_live {
                return false;
            }
            match self
                .live
                .compare_exchange(live, live + 1, Ordering::SeqCst, Ordering::SeqCst)
            {
                Ok(_) => return true,
                Err(now) => live = now,
            }
        }
    }

    /// Judge one request within the deadline. The inputs are owned because the worker may outlive this call.
    ///
    /// # Errors
    /// [`Refused`]: the chain's own refusal; `ModuleTimedOut` (by the door) when the step did not finish in time or too many workers
    /// are stuck; `GuardFailed` (by the door) when the worker could not start or died. The caller outside the door hears the one equal
    /// refusal; these codes are for the audit.
    pub fn judge(
        &self,
        registry: Arc<dyn GuardRegistry>,
        facts: Arc<dyn ActorFacts>,
        mark: HighWaterMark,
        target: Target,
        watch: Arc<dyn Stopwatch>,
    ) -> Result<Passed, Refused> {
        let door = |code| Refused::new(OperatorRef::door(), code);
        if !self.reserve() {
            return Err(door(RefusalCode::ModuleTimedOut));
        }
        let state = Arc::new(AtomicU8::new(RUNNING));
        let (send, receive) = mpsc::sync_channel(1);
        let slot = Slot {
            live: Arc::clone(&self.live),
            stuck: Arc::clone(&self.stuck),
            state: Arc::clone(&state),
        };
        let chain = Arc::clone(&self.chain);
        let started = thread::Builder::new()
            .name("door-guard-chain".to_owned())
            .spawn({
                let state = Arc::clone(&state);
                move || {
                    let _slot = slot;
                    let answer = chain.judge(&*registry, &*facts, &mark, &target, &*watch);
                    let _ = send.send(answer);
                    let _ =
                        state.compare_exchange(RUNNING, DONE, Ordering::SeqCst, Ordering::SeqCst);
                }
            });
        if started.is_err() {
            // The closure (and with it the slot) is dropped when the spawn fails, which gives the slot back.
            return Err(door(RefusalCode::GuardFailed));
        }
        match receive.recv_timeout(self.ceiling) {
            Ok(answer) => answer,
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(door(RefusalCode::GuardFailed)),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                self.stuck.fetch_add(1, Ordering::SeqCst);
                if state
                    .compare_exchange(RUNNING, LATE, Ordering::SeqCst, Ordering::SeqCst)
                    .is_err()
                {
                    // The worker finished between the timeout and now: it is not stuck, and its answer is waiting.
                    self.stuck.fetch_sub(1, Ordering::SeqCst);
                    return receive
                        .try_recv()
                        .unwrap_or_else(|_| Err(door(RefusalCode::ModuleTimedOut)));
                }
                Err(door(RefusalCode::ModuleTimedOut))
            }
        }
    }
}

#[cfg(test)]
#[path = "deadline_tests.rs"]
mod tests;
